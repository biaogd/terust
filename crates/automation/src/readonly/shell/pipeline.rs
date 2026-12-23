//! Bash binds redirections to the preceding stage and pipes more tightly
//! than && / ||. Tree-sitter can nest a list under either of those nodes.
//! Walk only these three wrappers, never through quotes or grouped commands.
use super::*;

pub(super) struct Pipeline<'a> {
    pub(super) previous_success: Option<bool>,
    pub(super) nodes: Vec<Node<'a>>,
}

pub(super) fn split(node: Node<'_>, depth: usize) -> Result<Vec<Pipeline<'_>>, Review> {
    let mut out = vec![Pipeline {
        previous_success: None,
        nodes: vec![],
    }];
    append(node, depth, &mut out)?;
    Ok(out)
}

fn append<'a>(node: Node<'a>, depth: usize, out: &mut Vec<Pipeline<'a>>) -> Result<(), Review> {
    if depth > 32 {
        return Err(Unknown);
    }
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor).filter(|n| n.kind() != "comment");
    match node.kind() {
        "list" | "pipeline" => {
            append(children.next().ok_or(Unknown)?, depth + 1, out)?;
            while let Some(op) = children.next() {
                match (node.kind(), op.kind()) {
                    ("list", "&&" | "||") => out.push(Pipeline {
                        previous_success: Some(op.kind() == "&&"),
                        nodes: vec![],
                    }),
                    ("pipeline", "|") => out.last_mut().ok_or(Unknown)?.nodes.push(op),
                    _ => return Err(Unknown),
                }
                append(children.next().ok_or(Unknown)?, depth + 1, out)?;
            }
        }
        "redirected_statement" => {
            append(children.next().ok_or(Unknown)?, depth + 1, out)?;
            for redirect in children {
                if redirect.kind() != "file_redirect" {
                    return Err(Unknown);
                }
                out.last_mut().ok_or(Unknown)?.nodes.push(redirect);
            }
        }
        "file_redirect" => return Err(Unknown),
        _ if node.is_named() => out.last_mut().ok_or(Unknown)?.nodes.push(node),
        _ => return Err(Unknown),
    }
    Ok(())
}

impl Compiler<'_> {
    pub(super) fn pipeline(&mut self, nodes: &[Node], depth: usize) -> Checked {
        let mut output = String::new();
        let mut refusal = None;
        let mut pipes = 0;
        let mut previous_reviewed = false;
        for &node in nodes {
            match node.kind() {
                "|" => {
                    pipes += 1;
                    if pipes > 4 {
                        return Err(Unknown);
                    }
                    output.push_str(" | ");
                }
                "file_redirect" => match &self.input[node.byte_range()] {
                    "2>&1" | "2>& 1" => output.push_str(" 2>&1"),
                    "2>/dev/null" | "2> /dev/null" => output.push_str(" 2>/dev/null"),
                    ">/dev/null" | "> /dev/null" | "1>/dev/null" | "1> /dev/null" => {
                        output.push_str(" >/dev/null")
                    }
                    op if op.contains('>') => {
                        self.risks.push(RiskSpan {
                            range: node.byte_range(),
                            kind: RiskKind::Redirect,
                        });
                        refusal = Some(Write);
                    }
                    _ => return Err(Unknown),
                },
                _ => {
                    let before = self.checks.as_ref().map_or(0, Vec::len);
                    match self.statement(node, pipes > 0, depth) {
                        Ok(script) => output.push_str(&script),
                        Err(risk) => refusal = refusal.max(Some(risk)),
                    }
                    // Don't join across an omitted built-in step, a branch, or a
                    // new pipeline. Only adjacent reviewed commands share stdin.
                    if let Some(checks) = &mut self.checks {
                        let reviewed = node.kind() == "command" && checks.len() == before + 1;
                        if previous_reviewed && reviewed {
                            let filter = checks.pop().ok_or(Unknown)?;
                            let source = checks.last_mut().ok_or(Unknown)?;
                            source.push_str(" | ");
                            source.push_str(&filter);
                            self.joined_checks += 1;
                        }
                        previous_reviewed = reviewed;
                    }
                }
            }
            if output.len() > 65536 {
                return Err(Unknown);
            }
        }
        refusal.map_or(Ok(output), Err)
    }
}
