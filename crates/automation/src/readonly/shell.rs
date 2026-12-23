//! Lower a small Bash AST subset to fixed shell operators and validated argv.
//! Never splice a source range into the output, even on a partial parse.
use super::{
    Review::{self, Unknown, Write},
    command, tools,
};
use crate::ipc::{RiskKind, RiskSpan};
use std::collections::BTreeMap;
use terust_vault::mcp::Policy;
use tree_sitter::{Node, ParseOptions, Parser};

mod bindings;
mod fallback;
pub(crate) use fallback::candidate;
mod paths;
mod pipeline;
type Checked = Result<String, Review>;

#[derive(Debug)]
pub(crate) enum Plan {
    Shell(String),
    Batch(crate::files::Batch),
}

#[derive(Debug)]
pub(crate) struct Refusal {
    pub(super) severity: Review,
    pub(crate) risks: Vec<RiskSpan>,
}

fn parse(input: &str) -> Result<tree_sitter::Tree, RiskKind> {
    if input.len() > 8192 {
        return Err(RiskKind::Limit);
    }
    if input.chars().any(|c| {
        c.is_control() && !matches!(c, '\n' | '\t')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }) {
        return Err(RiskKind::Syntax);
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .map_err(|_| RiskKind::Syntax)?;
    // Bound work on ambiguous or malformed input, including error recovery.
    let mut budget = 1000usize;
    let mut stop = |_: &tree_sitter::ParseState| {
        budget = budget.saturating_sub(1);
        budget == 0
    };
    let mut parse_once = |bytes: &[u8]| {
        let tree = parser
            .parse_with_options(
                &mut |offset, _| bytes.get(offset..).unwrap_or_default(),
                None,
                Some(ParseOptions::new().progress_callback(&mut stop)),
            )
            .ok_or(RiskKind::Limit)?;
        let root = tree.root_node();
        if root.descendant_count() > 2048 {
            return Err(RiskKind::Limit);
        }
        if root.has_error() {
            return Err(RiskKind::Syntax);
        }
        Ok(tree)
    };
    let tree = parse_once(input.as_bytes())?;
    if !input.contains('\n') {
        return Ok(tree);
    }
    // After a multi-stage pipe, tree-sitter-bash sometimes treats the next
    // line as arguments of the last command. Only repair whitespace between
    // argv nodes. Preserve byte offsets, quotes and backslash continuations.
    let breaks = command_breaks(tree.root_node(), input.as_bytes());
    if breaks.is_empty() {
        return Ok(tree);
    }
    let mut fixed = input.as_bytes().to_vec();
    for offset in breaks {
        fixed[offset] = b';';
    }
    let tree = parse_once(&fixed)?;
    if !command_breaks(tree.root_node(), &fixed).is_empty() {
        return Err(RiskKind::Syntax);
    }
    Ok(tree)
}

fn command_breaks(root: Node, input: &[u8]) -> Vec<usize> {
    let mut breaks = vec![];
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        let mut previous = node.start_byte();
        for child in node.children(&mut cursor) {
            if node.kind() == "command" {
                let gap = &input[previous..child.start_byte()];
                if gap.iter().all(u8::is_ascii_whitespace)
                    && let Some(index) = gap.iter().position(|&b| b == b'\n')
                {
                    breaks.push(previous + index);
                }
                previous = child.end_byte();
            }
            if child.start_position().row != child.end_position().row {
                stack.push(child);
            }
        }
    }
    breaks
}

pub(crate) fn plan(input: &str, policy: &Policy) -> Result<Plan, Refusal> {
    let whole = |kind| Refusal {
        severity: Unknown,
        risks: vec![RiskSpan {
            range: 0..input.len(),
            kind,
        }],
    };
    let tree = parse(input).map_err(whole)?;
    let root = tree.root_node();
    let mut compiler = Compiler::new(input, policy);
    let severity = match compiler.statement(root, false, 0) {
        Ok(result) if result.len() <= 65536 => return Ok(Plan::Shell(result)),
        Ok(_) => return Err(whole(RiskKind::Limit)),
        Err(reason) => reason,
    };
    if compiler.commands > 64 || compiler.iterations > 32 || compiler.risks.len() > 64 {
        return Err(whole(RiskKind::Limit));
    }
    if severity == Unknown
        && policy.files != terust_vault::mcp::Files::Disabled
        && let Ok(batch) = Compiler::new(input, policy).paths(root)
    {
        return Ok(Plan::Batch(batch));
    }
    Err(Refusal {
        severity,
        risks: compiler.risks,
    })
}

impl Refusal {
    pub(crate) fn into_risks(self) -> Vec<RiskSpan> {
        debug_assert!(self.severity != Write || !self.risks.is_empty());
        self.risks
    }
}

fn risk_kind(node: Node, input: &str, severity: Review, policy: &Policy) -> RiskKind {
    // A valid bracketed file test may depend on the granted SFTP directory.
    // The second pass still has to validate the operator and the full path.
    if severity == Unknown
        && node.kind() == "test_command"
        && node
            .named_child(0)
            .is_some_and(|n| n.kind() == "unary_expression")
    {
        return RiskKind::Unverified;
    }
    if node.kind() != "command" {
        return if severity == Write {
            RiskKind::Change
        } else {
            RiskKind::Syntax
        };
    }
    let name = node
        .child_by_field_name("name")
        .map(|n| &input[n.byte_range()])
        .unwrap_or("");
    let command = name.rsplit('/').next().unwrap_or(name);
    if severity == Write {
        return match command {
            "rm" | "rmdir" | "find" => RiskKind::Delete,
            "chmod" | "chown" => RiskKind::Permissions,
            "systemctl" => RiskKind::Service,
            _ => RiskKind::Change,
        };
    }
    let q = &policy.queries;
    match command {
        "sudo" | "doas" | "su" => RiskKind::Elevated,
        "bash" | "sh" | "zsh" | "eval" | "source" | "." | "python" | "python3" | "node" => {
            RiskKind::Script
        }
        "docker" if !q.docker => RiskKind::ToolPermission,
        "git" if !q.git => RiskKind::ToolPermission,
        "kubectl" if q.kubernetes.is_none() => RiskKind::ToolPermission,
        _ => RiskKind::Unverified,
    }
}

#[derive(Clone)]
enum Value {
    Literal(String),
    Pid(usize),
}

#[derive(Clone)]
struct Compiler<'a> {
    input: &'a str,
    policy: &'a Policy,
    commands: usize,
    iterations: usize,
    vars: BTreeMap<String, Value>,
    risks: Vec<RiskSpan>,
    // A virtual SFTP cwd cannot be inherited by a separate SSH channel.
    scoped: bool,
    // Only the separate, opt-in second pass may collect Jev candidates.
    checks: Option<Vec<String>>,
    // Adjacent SSH stages share one template line but still count separately.
    joined_checks: usize,
}

impl<'a> Compiler<'a> {
    fn new(input: &'a str, policy: &'a Policy) -> Self {
        Self {
            input,
            policy,
            commands: 0,
            iterations: 0,
            vars: BTreeMap::new(),
            risks: Vec::new(),
            scoped: false,
            checks: None,
            joined_checks: 0,
        }
    }

    fn charge(&mut self) -> Result<(), Review> {
        self.commands += 1;
        if self.commands > 64 {
            return Err(Unknown);
        }
        Ok(())
    }

    fn literal(&self, node: Node) -> Checked {
        let result = self.decode(node)?;
        if result.len() > 4096 {
            return Err(Unknown);
        }
        Ok(result)
    }

    fn decode(&self, node: Node) -> Checked {
        let s = &self.input[node.byte_range()];
        match node.kind() {
            "word" | "number" | "test_operator"
                if s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_./:@%+=,-".contains(&b)) =>
            {
                Ok(s.into())
            }
            "raw_string" => Ok(s
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .ok_or(Unknown)?
                .into()),
            "simple_expansion" | "expansion" => match self.binding(node)? {
                Value::Literal(s) => Ok(s.clone()),
                Value::Pid(_) => Err(Unknown),
            },
            "string_content" => {
                let mut value = String::new();
                let mut chars = s.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '$' | '\x60' => return Err(Unknown),
                        '\\' => match chars.next().ok_or(Unknown)? {
                            '\n' => {}
                            next @ ('"' | '\\' | '$' | '\x60') => value.push(next),
                            next => value.extend(['\\', next]),
                        },
                        _ => value.push(c),
                    }
                }
                Ok(value)
            }
            "string" | "concatenation" => {
                let mut result = String::new();
                let mut cursor = node.walk();
                for part in node.children(&mut cursor) {
                    if node.kind() == "string" && part.kind() == "\"" {
                        continue;
                    }
                    if !matches!(
                        part.kind(),
                        "word"
                            | "number"
                            | "raw_string"
                            | "string"
                            | "string_content"
                            | "simple_expansion"
                            | "expansion"
                    ) {
                        return Err(Unknown);
                    }
                    result.push_str(&self.literal(part)?);
                    if result.len() > 4096 {
                        return Err(Unknown);
                    }
                }
                Ok(result)
            }
            _ => Err(Unknown),
        }
    }

    fn simple(&mut self, node: Node, piped: bool) -> Checked {
        self.charge()?;
        if node.child_count() > 32 {
            return Err(Unknown);
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        let (cmd, args) = match children.as_slice() {
            [left, expr, right]
                if !piped && matches!((left.kind(), right.kind()), ("[", "]") | ("[[", "]]")) =>
            {
                return self.condition(*expr, 0);
            }
            [name, rest @ ..] if name.kind() == "command_name" => {
                let cmd = &self.input[name.byte_range()];
                if !piped
                    && cmd == "ps"
                    && rest.len() >= 2
                    && self.literal(rest[0])? == "-p"
                    && let Ok(Value::Pid(id)) = self.binding(rest[1])
                {
                    let tail = rest[2..]
                        .iter()
                        .map(|n| self.literal(*n))
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut query = format!("{} ps '-p' \"$terust_pid_{id}\"", super::ENV);
                    match tail.as_slice() {
                        [] => {}
                        [opt, fields] if opt == "-o" && super::process_fields(fields) => {
                            query.push_str(" '-o' ");
                            query.push_str(&super::quote(fields));
                        }
                        _ => return Err(Unknown),
                    }
                    return Ok(query);
                }
                let args = rest
                    .iter()
                    .map(|n| self.literal(*n))
                    .collect::<Result<Vec<_>, _>>()?;
                (cmd, args)
            }
            _ => return Err(Unknown),
        };
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        if self.scoped && !piped {
            match super::system_command(cmd) {
                "pwd" | "set" => return Err(Unknown),
                "ls" | "du" | "stat" | "file" | "readlink"
                    if !args.last().is_some_and(|path| path.starts_with('/')) =>
                {
                    return Err(Unknown);
                }
                "df" | "test" if args.last().is_some_and(|s| s.trim_end_matches('/') == ".") => {
                    return Err(Unknown);
                }
                _ => {}
            }
        }
        // Only emit fixed builtins. They affect this one fresh exec shell.
        if !piped && cmd == "set" {
            return match args.as_slice() {
                ["-e"] => Ok("set -e".into()),
                ["-u"] => Ok("set -u".into()),
                ["-eu" | "-ue"] => Ok("set -eu".into()),
                _ => Err(Unknown),
            };
        }
        if !piped && matches!(cmd, "docker" | "kubectl" | "git") {
            return match tools::compile(self.policy, cmd, &args) {
                Err(Unknown) => {
                    let checks = self.checks.as_mut().ok_or(Unknown)?;
                    let (script, check) = tools::review(self.policy, cmd, &args)?;
                    checks.push(check);
                    Ok(script)
                }
                result => result,
            };
        }
        match command(cmd, &args, piped) {
            Err(Unknown) => {
                let checks = self.checks.as_mut().ok_or(Unknown)?;
                let cmd = super::system_command(cmd);
                checks.push(fallback::diagnostic(cmd, &args, piped).ok_or(Unknown)?);
                Ok(super::render(cmd, &args))
            }
            result => result,
        }
    }

    fn statement(&mut self, node: Node, piped: bool, depth: usize) -> Checked {
        // Only mark the innermost rejected statement, never its enclosing
        // list/branch. The decision itself is made solely by lower().
        let before = self.risks.len();
        let result = self.lower(node, piped, depth);
        if let Err(severity) = result
            && self.risks.len() == before
        {
            self.risks.push(RiskSpan {
                range: node.byte_range(),
                kind: risk_kind(node, self.input, severity, self.policy),
            });
        }
        result
    }

    fn lower(&mut self, node: Node, piped: bool, depth: usize) -> Checked {
        if depth > 32 {
            return Err(Unknown);
        }
        match node.kind() {
            "command" | "test_command" => return self.simple(node, piped),
            "variable_assignment" if depth == 1 && !piped => return self.assign(node),
            "for_statement" if !piped => return self.for_loop(node, depth),
            "case_statement" if !piped => return self.case(node, depth),
            _ if piped => return Err(Unknown),
            "list" | "pipeline" | "redirected_statement" => {
                let mut output = String::new();
                let mut refusal = None;
                for group in pipeline::split(node, depth)? {
                    if let Some(success) = group.previous_success {
                        output.push_str(if success { " && " } else { " || " });
                    }
                    match self.pipeline(&group.nodes, depth + 1) {
                        Ok(script) => output.push_str(&script),
                        Err(risk) => refusal = refusal.max(Some(risk)),
                    }
                    if output.len() > 65536 {
                        return Err(Unknown);
                    }
                }
                return refusal.map_or(Ok(output), Err);
            }
            "program" | "subshell" | "compound_statement" | "do_group" | "if_statement"
            | "elif_clause" | "else_clause" => {}
            _ => return Err(Unknown),
        }

        // tree-sitter represents newlines as gaps. Rebuild statement separators
        // explicitly and preserve list/pipeline precedence and short-circuiting.
        let mut out = String::new();
        let mut refusal = None;
        let mut separator = "";
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let token = match child.kind() {
                "comment" | ";" | "do" | "done" => continue,
                "(" => "( ",
                ")" => " )",
                "{" => "{ ",
                "}" => "; }",
                "if" => "if ",
                "then" => "; then ",
                "elif" => "elif ",
                "else" => "else ",
                "fi" if !separator.is_empty() => "; fi",
                _ if child.is_named() => {
                    if matches!(child.kind(), "else_clause" | "elif_clause") && separator.is_empty()
                    {
                        return Err(Unknown);
                    }
                    match self.statement(child, false, depth + 1) {
                        Ok(statement) => {
                            out.push_str(separator);
                            out.push_str(&statement);
                            if out.len() > 65536 {
                                return Err(Unknown);
                            }
                        }
                        Err(risk) => refusal = refusal.max(Some(risk)),
                    }
                    separator = "; ";
                    continue;
                }
                _ => return Err(Unknown),
            };
            out.push_str(token);
            separator = "";
        }
        if let Some(reason) = refusal {
            return Err(reason);
        }
        if out.is_empty()
            || (matches!(node.kind(), "else_clause" | "elif_clause") && separator.is_empty())
        {
            return Err(Unknown);
        }
        Ok(out)
    }
}
