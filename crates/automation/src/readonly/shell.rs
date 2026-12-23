//! Lower a small Bash AST subset to fixed shell operators and validated argv.
//! Never splice a source range into the output, even on a partial parse.
use super::{
    Review::{self, Unknown, Write},
    command,
};
use tree_sitter::{Node, ParseOptions, Parser};

type Checked = Result<String, Review>;

pub(crate) fn compile(input: &str) -> Checked {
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
    let mut compiler = Compiler { input, commands: 0 };
    compiler.statement(root, false, 0)
}

struct Compiler<'a> {
    input: &'a str,
    commands: usize,
}

impl Compiler<'_> {
    fn literal(&self, node: Node) -> Checked {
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
            "string" => {
                let inner = s
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .ok_or(Unknown)?;
                let mut value = String::new();
                let mut chars = inner.chars();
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
            "concatenation" => {
                let mut result = String::new();
                let mut cursor = node.walk();
                for part in node.children(&mut cursor) {
                    if !matches!(part.kind(), "word" | "number" | "raw_string" | "string") {
                        return Err(Unknown);
                    }
                    result.push_str(&self.literal(part)?);
                }
                Ok(result)
            }
            _ => Err(Unknown),
        }
    }

    fn simple(&mut self, node: Node, piped: bool) -> Checked {
        self.commands += 1;
        if self.commands > 64 || node.child_count() > 32 {
            return Err(Unknown);
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        let (cmd, args) = match children.as_slice() {
            [left, expr, right]
                if left.kind() == "["
                    && right.kind() == "]"
                    && expr.kind() == "unary_expression" =>
            {
                let mut c = expr.walk();
                (
                    "test",
                    expr.children(&mut c)
                        .map(|n| self.literal(n))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            [name, rest @ ..] if name.kind() == "command_name" => {
                let cmd = &self.input[name.byte_range()];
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
        command(cmd, &args, piped)
    }

    fn statement(&mut self, node: Node, piped: bool, depth: usize) -> Checked {
        if depth > 32 {
            return Err(Unknown);
        }
        match node.kind() {
            "command" | "test_command" => return self.simple(node, piped),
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
            "program" | "list" | "pipeline" | "subshell" | "compound_statement"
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
                "comment" | ";" => continue,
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
