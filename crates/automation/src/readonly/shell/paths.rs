//! Assemble ordered queries before dispatch. File operands never become
//! shell arguments and file pipelines only run through local filters.
use super::*;
use crate::files::{Batch, Gate};

impl Compiler<'_> {
    pub(super) fn paths(&mut self, root: Node) -> Result<Batch, Review> {
        self.scoped = true;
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
                                        self.path_step(&mut batch, step, Gate::Branch(false))?;
                                    }
                                }
                            }
                            "command" | "test_command" | "pipeline" | "redirected_statement" => {
                                if gate == Gate::Check && checked {
                                    return Err(Unknown);
                                }
                                self.path_step(&mut batch, n, gate)?;
                                checked = true;
                            }
                            _ => return Err(Unknown),
                        }
                    }
                    batch.end_branch();
                }
                _ => self.path_step(&mut batch, child, Gate::Always)?,
            }
        }
        batch.finish().ok_or(Unknown)
    }

    fn path_step(&mut self, batch: &mut Batch, node: Node, gate: Gate) -> Result<(), Review> {
        for group in pipeline::split(node, 1)? {
            let next = match group.previous_success {
                None => gate,
                Some(true) if gate == Gate::Always => Gate::Success,
                Some(false) if gate == Gate::Always => Gate::Failure,
                _ => return Err(Unknown),
            };
            if let [single] = group.nodes.as_slice() {
                self.path_command(batch, *single, next)?;
                continue;
            }
            // A failed SSH pipeline must not leave partial Jev templates behind.
            let mut trial = self.clone();
            match trial.pipeline(&group.nodes, 2) {
                Ok(script) => {
                    *self = trial;
                    batch.query(next, script);
                }
                Err(Write) => return Err(Write),
                Err(Unknown) => self.file_pipeline(batch, &group.nodes, next)?,
            }
        }
        Ok(())
    }

    fn file_pipeline(
        &mut self,
        batch: &mut Batch,
        nodes: &[Node],
        gate: Gate,
    ) -> Result<(), Review> {
        let (first, rest) = nodes.split_first().ok_or(Unknown)?;
        if self.checks.is_none()
            || first.kind() != "command"
            || !(2..=8).contains(&rest.len())
            || rest.len() % 2 != 0
        {
            return Err(Unknown);
        }
        let name = first.child_by_field_name("name").ok_or(Unknown)?;
        let source = &self.input[name.byte_range()];
        if !matches!(source, "cat" | "head" | "tail" | "grep" | "wc") {
            return Err(Unknown);
        }
        self.path_command(batch, *first, gate)?;
        let mut template = if matches!(source, "grep" | "wc") {
            self.checks.as_mut().and_then(Vec::pop).ok_or(Unknown)?
        } else {
            batch.source_template().ok_or(Unknown)?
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
        Ok(())
    }

    fn path_command(&mut self, batch: &mut Batch, node: Node, gate: Gate) -> Result<(), Review> {
        if node.child_count() > 32 {
            return Err(Unknown);
        }
        let mut c = node.walk();
        let nodes: Vec<_> = node.children(&mut c).collect();
        let (cmd, args) = match (node.kind(), nodes.as_slice()) {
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
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if batch.push(gate, cmd, &args).is_some() {
            return self.charge();
        }
        if let Some(checks) = self.checks.as_mut()
            && matches!(cmd, "grep" | "wc")
            && let Some((file, opts)) = args.split_last()
            && batch.push(gate, "cat", &[file]).is_some()
        {
            checks.push(batch.filter(cmd, opts, true).ok_or(Unknown)?);
            return self.charge();
        }
        let script = self.statement(node, false, 2)?;
        batch.query(gate, script);
        Ok(())
    }
}
