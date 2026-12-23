//! Lower a small Bash AST subset to fixed shell operators and validated argv.
//! Never splice a source range into the output, even on a partial parse.
use super::{
    Review::{self, Unknown, Write},
    command, tools,
};
use std::collections::BTreeMap;
use terust_vault::mcp::Policy;
use tree_sitter::{Node, ParseOptions, Parser};

mod bindings;
mod paths;
type Checked = Result<String, Review>;

#[derive(Debug)]
pub(crate) enum Plan {
    Shell(String),
    Files(crate::files::Batch),
}

pub(crate) fn plan(input: &str, policy: &Policy) -> Result<Plan, Review> {
    if input.len() > 8192
        || input.chars().any(|c| {
            c.is_control() && !matches!(c, '\n' | '\t')
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err(Unknown);
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .map_err(|_| Unknown)?;
    // Bound work on ambiguous or malformed input, including error recovery.
    let mut budget = 1000usize;
    let mut stop = |_: &tree_sitter::ParseState| {
        budget = budget.saturating_sub(1);
        budget == 0
    };
    let tree = parser
        .parse_with_options(
            &mut |offset, _| input.as_bytes().get(offset..).unwrap_or_default(),
            None,
            Some(ParseOptions::new().progress_callback(&mut stop)),
        )
        .ok_or(Unknown)?;
    let root = tree.root_node();
    if root.has_error() || root.descendant_count() > 2048 {
        return Err(Unknown);
    }
    let mut compiler = Compiler::new(input, policy);
    match compiler.statement(root, false, 0) {
        Ok(result) if result.len() <= 65536 => Ok(Plan::Shell(result)),
        Err(Unknown) if policy.files != terust_vault::mcp::Files::Disabled => {
            Compiler::new(input, policy).paths(root).map(Plan::Files)
        }
        Err(reason) => Err(reason),
        _ => Err(Unknown),
    }
}

#[derive(Clone)]
enum Value {
    Literal(String),
    Pid(usize),
}

struct Compiler<'a> {
    input: &'a str,
    policy: &'a Policy,
    commands: usize,
    iterations: usize,
    vars: BTreeMap<String, Value>,
}

impl<'a> Compiler<'a> {
    fn new(input: &'a str, policy: &'a Policy) -> Self {
        Self {
            input,
            policy,
            commands: 0,
            iterations: 0,
            vars: BTreeMap::new(),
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
            return tools::compile(self.policy, cmd, &args);
        }
        command(cmd, &args, piped)
    }

    fn statement(&mut self, node: Node, piped: bool, depth: usize) -> Checked {
        if depth > 32 {
            return Err(Unknown);
        }
        match node.kind() {
            "command" | "test_command" => return self.simple(node, piped),
            "variable_assignment" if depth == 1 && !piped => return self.assign(node),
            "for_statement" if !piped => return self.for_loop(node, depth),
            "case_statement" if !piped => return self.case(node, depth),
            "redirected_statement" => {
                let mut cursor = node.walk();
                let mut children = node.children(&mut cursor);
                let body = children.next().ok_or(Unknown)?;
                if body.kind() == "file_redirect" {
                    return Err(Unknown);
                }
                let mut out = self.statement(body, piped, depth + 1);
                for redirect in children {
                    if redirect.kind() != "file_redirect" {
                        return Err(Unknown);
                    }
                    let op = &self.input[redirect.byte_range()];
                    let fixed = match op {
                        "2>&1" | "2>& 1" => " 2>&1",
                        "2>/dev/null" | "2> /dev/null" => " 2>/dev/null",
                        ">/dev/null" | "> /dev/null" | "1>/dev/null" | "1> /dev/null" => {
                            " >/dev/null"
                        }
                        _ if op.contains('>') => return Err(Write),
                        _ => return Err(Unknown),
                    };
                    if let Ok(text) = &mut out {
                        text.push_str(fixed);
                    }
                }
                return out;
            }
            _ if piped => return Err(Unknown),
            "program" | "list" | "pipeline" | "subshell" | "compound_statement" | "do_group"
            | "if_statement" | "elif_clause" | "else_clause" => {}
            _ => return Err(Unknown),
        }

        // tree-sitter represents newlines as gaps. Rebuild statement separators
        // explicitly and preserve list/pipeline precedence and short-circuiting.
        let mut out = String::new();
        let mut refusal = None;
        let mut stages = 0;
        let mut separator = "";
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let token = match child.kind() {
                "comment" | ";" | "do" | "done" => continue,
                "|" if node.kind() == "pipeline" => {
                    stages += 1;
                    if stages > 4 {
                        return Err(Unknown);
                    }
                    " | "
                }
                "&&" if node.kind() == "list" => " && ",
                "||" if node.kind() == "list" => " || ",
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
                    match self.statement(child, stages > 0, depth + 1) {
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
