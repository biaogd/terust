//! A separate plan for directory-scoped operations. Accept the complete
//! batch or abandon it without reading anything. No shell fallback at runtime.
use super::*;
use crate::files::{Batch, Gate};

impl Compiler<'_> {
    pub(super) fn paths(&mut self, root: Node) -> Result<Batch, Review> {
        let mut batch = Batch::new(&self.policy.root).ok_or(Unknown)?;
        let mut c = root.walk();
        for child in root.children(&mut c) {
            match child.kind() {
                "comment" | ";" => {}
                "variable_assignment" => {
                    let code = self.assign(child)?;
                    if code != ":" {
                        return Err(Unknown);
                    }
                }
                "if_statement" => {
                    let mut cursor = child.walk();
                    let mut gate = Gate::Check;
                    let mut checked = false;
                    for n in child.children(&mut cursor) {
                        match n.kind() {
                            "if" | "comment" | ";" | "fi" => {}
                            "then" if checked => gate = Gate::Branch(true),
                            "else_clause" => {
                                let mut c = n.walk();
                                for step in n.children(&mut c) {
                                    if !matches!(step.kind(), "else" | "comment" | ";") {
                                        self.path_step(&mut batch, step, Gate::Branch(false), 0)?;
                                    }
                                }
                            }
                            "command" | "test_command" => {
                                if gate == Gate::Check && checked {
                                    return Err(Unknown);
                                }
                                self.path_step(&mut batch, n, gate, 0)?;
                                checked = true;
                            }
                            _ => return Err(Unknown),
                        }
                    }
                    batch.end_branch();
                }
                _ => self.path_step(&mut batch, child, Gate::Always, 0)?,
            }
        }
        batch.finish().ok_or(Unknown)
    }

    fn path_step(
        &mut self,
        batch: &mut Batch,
        node: Node,
        gate: Gate,
        depth: usize,
    ) -> Result<(), Review> {
        if depth > 32 || node.child_count() > 32 {
            return Err(Unknown);
        }
        let mut c = node.walk();
        let nodes: Vec<_> = node.children(&mut c).collect();
        let (cmd, args) = match (node.kind(), nodes.as_slice()) {
            ("pipeline", [first, rest @ ..])
                if self.checks.is_some()
                    && first.kind() == "command"
                    && (2..=8).contains(&rest.len())
                    && rest.len() % 2 == 0 =>
            {
                let name = first.child_by_field_name("name").ok_or(Unknown)?;
                let source = &self.input[name.byte_range()];
                if !matches!(source, "cat" | "head" | "tail" | "grep" | "wc") {
                    return Err(Unknown);
                }
                self.path_step(batch, *first, gate, depth + 1)?;
                let mut template = if matches!(source, "grep" | "wc") {
                    self.checks.as_mut().and_then(Vec::pop).ok_or(Unknown)?
                } else {
                    format!("{source} FILE")
                };
                for [pipe, step] in rest.as_chunks::<2>().0 {
                    if pipe.kind() != "|" || step.kind() != "command" || step.child_count() > 32 {
                        return Err(Unknown);
                    }
                    self.charge()?;
                    let mut cursor = step.walk();
                    let mut words = step.children(&mut cursor);
                    let name = words
                        .next()
                        .filter(|n| n.kind() == "command_name")
                        .ok_or(Unknown)?;
                    let args = words
                        .map(|n| self.literal(n))
                        .collect::<Result<Vec<_>, _>>()?;
                    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
                    template.push_str(" | ");
                    template.push_str(
                        &batch
                            .filter(&self.input[name.byte_range()], &args, false)
                            .ok_or(Unknown)?,
                    );
                }
                self.checks.as_mut().ok_or(Unknown)?.push(template);
                return Ok(());
            }
            ("list", [left, op, right]) if gate == Gate::Always => {
                let next = match op.kind() {
                    "&&" => Gate::Success,
                    "||" => Gate::Failure,
                    _ => return Err(Unknown),
                };
                self.path_step(batch, *left, gate, depth + 1)?;
                return self.path_step(batch, *right, next, depth + 1);
            }
            ("test_command", [_, expr, _]) if expr.kind() == "unary_expression" => {
                let mut c = expr.walk();
                (
                    "test",
                    expr.children(&mut c)
                        .map(|n| self.literal(n))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            ("command", [name, rest @ ..]) if name.kind() == "command_name" => {
                let args = rest
                    .iter()
                    .map(|n| self.literal(*n))
                    .collect::<Result<Vec<_>, _>>()?;
                (&self.input[name.byte_range()], args)
            }
            _ => return Err(Unknown),
        };
        self.charge()?;
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(checks) = self.checks.as_mut()
            && matches!(cmd, "grep" | "wc")
        {
            let (file, opts) = args.split_last().ok_or(Unknown)?;
            batch.push(gate, "cat", &[file]).ok_or(Unknown)?;
            checks.push(batch.filter(cmd, opts, true).ok_or(Unknown)?);
            return Ok(());
        }
        batch.push(gate, cmd, &args).ok_or(Unknown)
    }
}
