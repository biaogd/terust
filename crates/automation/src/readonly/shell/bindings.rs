//! Fold literals at compile time. Dynamic values have a dedicated, checked
//! slot and may only be consumed as the PID operand of ps.
use super::*;

fn identifier(key: &str) -> bool {
    key.len() <= 64
        && key.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            key,
            "PATH"
                | "IFS"
                | "HOME"
                | "SHELL"
                | "PWD"
                | "CDPATH"
                | "ENV"
                | "BASH_ENV"
                | "USER"
                | "LANG"
                | "UID"
                | "EUID"
                | "RANDOM"
                | "SECONDS"
                | "BASHOPTS"
                | "SHELLOPTS"
        )
        && !["LD_", "DYLD_", "LC_", "GIT_", "terust_"]
            .iter()
            .any(|p| key.starts_with(p))
}

impl Compiler<'_> {
    pub(super) fn binding(&self, node: Node) -> Result<&Value, Review> {
        let raw = &self.input[node.byte_range()];
        let raw = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw);
        let key = raw.strip_prefix('$').ok_or(Unknown)?;
        let key = key
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or(key);
        self.vars.get(key).ok_or(Unknown)
    }

    pub(super) fn assign(&mut self, node: Node) -> Checked {
        self.charge()?;
        let mut c = node.walk();
        let fields: Vec<_> = node.children(&mut c).collect();
        let [key, op, value] = fields.as_slice() else {
            return Err(Unknown);
        };
        let key = &self.input[key.byte_range()];
        if op.kind() != "=" || !identifier(key) {
            return Err(Unknown);
        }
        if value.kind() != "command_substitution" {
            let text = self.literal(*value)?;
            self.vars.insert(key.into(), Value::Literal(text));
            return Ok(":".into());
        }
        let mut c = value.walk();
        let parts: Vec<_> = value.children(&mut c).collect();
        let [open, inner, close] = parts.as_slice() else {
            return Err(Unknown);
        };
        if open.kind() != "$("
            || close.kind() != ")"
            || inner.kind() != "command"
            || inner.child_count() > 12
        {
            return Err(Unknown);
        }
        let mut c = inner.walk();
        let mut words = inner.children(&mut c);
        let name = words.next().ok_or(Unknown)?;
        if name.kind() != "command_name" {
            return Err(Unknown);
        }
        let cmd = &self.input[name.byte_range()];
        let args = words
            .map(|n| self.literal(n))
            .collect::<Result<Vec<_>, _>>()?;
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        match (cmd, args.as_slice()) {
            ("pgrep", [_] | ["-x" | "-n" | "-o", _]) => {}
            (
                "systemctl",
                ["show", unit, "-p", "MainPID", "--value"]
                | ["show", unit, "--value", "-p", "MainPID"]
                | ["show", unit, "--property=MainPID", "--value"],
            ) if super::super::name(unit) => {}
            _ => return Err(Unknown),
        }
        self.charge()?;
        let query = command(cmd, &args, false)?;
        let id = self.commands;
        self.vars.insert(key.into(), Value::Pid(id));
        // Match one positive decimal PID. Even a failed producer with usable
        // stdout must stop the batch, independently of errexit.
        Ok(format!(
            "terust_pid_{id}=$({query}) || exit 125; case \"$terust_pid_{id}\" in ''|0*|*[!0123456789]*|???????????*) exit 125;; esac; [ \"$terust_pid_{id}\" -le 2147483647 ] || exit 125"
        ))
    }

    pub(super) fn for_loop(&mut self, node: Node, depth: usize) -> Checked {
        let mut c = node.walk();
        let parts: Vec<_> = node
            .children(&mut c)
            .filter(|n| !matches!(n.kind(), "comment" | ";"))
            .collect();
        let [start, variable, keyword, items @ .., body] = parts.as_slice() else {
            return Err(Unknown);
        };
        let key = &self.input[variable.byte_range()];
        if start.kind() != "for"
            || keyword.kind() != "in"
            || body.kind() != "do_group"
            || items.is_empty()
            || !identifier(key)
            || self.vars.contains_key(key)
        {
            return Err(Unknown);
        }
        self.iterations += items.len();
        if self.iterations > 32 {
            return Err(Unknown);
        }
        let mut out = String::from("{ ");
        for item in items {
            let value = self.literal(*item)?;
            self.vars.insert(key.into(), Value::Literal(value));
            let step = self.statement(*body, false, depth + 1);
            self.vars.remove(key);
            out.push_str(&step?);
            out.push_str("; ");
            if out.len() > 65536 {
                return Err(Unknown);
            }
        }
        out.push('}');
        Ok(out)
    }

    pub(super) fn case(&mut self, node: Node, depth: usize) -> Checked {
        let mut c = node.walk();
        let parts: Vec<_> = node
            .children(&mut c)
            .filter(|n| n.kind() != "comment")
            .collect();
        let [_, expr, keyword, arms @ .., end] = parts.as_slice() else {
            return Err(Unknown);
        };
        if keyword.kind() != "in" || end.kind() != "esac" || arms.is_empty() {
            return Err(Unknown);
        }
        let value = self.literal(*expr)?;
        let mut selected = None;
        let mut refusal = None;
        for arm in arms {
            if arm.kind() != "case_item" {
                return Err(Unknown);
            }
            let mut cursor = arm.walk();
            let mut patterns = true;
            let mut matches = false;
            let mut statements = Vec::new();
            for n in arm.children(&mut cursor) {
                match n.kind() {
                    "comment" => continue,
                    ")" if patterns => patterns = false,
                    "|" if patterns => {}
                    "word" | "extglob_pattern" | "number" if patterns => {
                        let pat = &self.input[n.byte_range()];
                        if pat != "*" && !super::super::name(pat) {
                            return Err(Unknown);
                        }
                        matches |= pat == "*" || pat == value;
                    }
                    ";" | ";;" if !patterns => {}
                    _ if !patterns && n.is_named() => match self.statement(n, false, depth + 1) {
                        Ok(code) => statements.push(code),
                        Err(reason) => refusal = refusal.max(Some(reason)),
                    },
                    _ => return Err(Unknown),
                }
            }
            if patterns || (statements.is_empty() && refusal.is_none()) {
                return Err(Unknown);
            }
            if matches && selected.is_none() {
                selected = Some(format!("{{ {}; }}", statements.join("; ")));
            }
        }
        if let Some(reason) = refusal {
            return Err(reason);
        }
        Ok(selected.unwrap_or_else(|| ":".into()))
    }

    pub(super) fn condition(&mut self, expr: Node, depth: usize) -> Checked {
        if depth > 12 {
            return Err(Unknown);
        }
        let mut c = expr.walk();
        let children: Vec<_> = expr.children(&mut c).collect();
        match (expr.kind(), children.as_slice()) {
            ("unary_expression", [op, operand]) => command(
                "test",
                &[&self.literal(*op)?, &self.literal(*operand)?],
                false,
            ),
            ("binary_expression", [lhs, op, rhs]) if matches!(op.kind(), "&&" | "||") => {
                self.charge()?;
                let left = self.condition(*lhs, depth + 1)?;
                let right = self.condition(*rhs, depth + 1)?;
                Ok(format!("( {left} {} {right} )", op.kind()))
            }
            ("binary_expression", [lhs, op, rhs]) if matches!(op.kind(), "=" | "==" | "!=") => {
                command(
                    "test",
                    &[
                        &self.literal(*lhs)?,
                        if op.kind() == "!=" { "!=" } else { "=" },
                        &self.literal(*rhs)?,
                    ],
                    false,
                )
            }
            _ => Err(Unknown),
        }
    }
}
