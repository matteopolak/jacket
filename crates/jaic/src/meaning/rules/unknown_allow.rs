//! `unknown_allow`: a `// jailint: allow(...)` comment that names a rule jailint does not have, or
//! a `jailint:` marker in a block comment, which is not read.
//!
//! ```jai
//! // jailint: allow(unused_varaible)
//! x := 1;
//! ```
//!
//! A misspelt name silences nothing, so the finding it was meant to hide stays, or worse, the
//! comment is kept for a rule that was renamed and quietly stops covering anything. Reports each
//! name in a line comment's `allow(...)` or `allow-file(...)` list that is not a rule, a category
//! or `all`, and suggests the closest rule name when one is near. The editor offers to swap in the
//! suggestion; `--fix` does not, since the nearest name may not be the one meant. `@jailint_allow(...)` notes are
//! not checked.
//!
//! A block comment has no fix: code may follow it on the line.
use crate::lexer::CommentKind;
use crate::lints::{Category, Edit, Fix};
use crate::meaning::{Finding, Site, State};
use crate::suppress::{directive, offset_in};

pub fn check(cx: &Site, _: &State, out: &mut Vec<Finding>) {
    for c in cx.comments {
        if c.kind == CommentKind::Block {
            if is_marker(c.body(cx.text)) {
                out.push(unread(c.span.start as usize, c.span.end as usize));
            }

            continue;
        }

        let Some((_, names)) = directive(c.body(cx.text)) else {
            continue;
        };

        for name in names {
            if name == "all"
                || Category::parse(name).is_some()
                || name == crate::lints::COMPILER
                || crate::lints::resolve(name).is_some()
            {
                continue;
            }

            let Some(start) = offset_in(cx.text, name) else {
                continue;
            };
            let near = closest(name);

            out.push(Finding {
                start,
                end: start + name.len(),
                message: format!("`{name}` is not a jailint rule, so this comment allows nothing"),
                label: None,
                help: Some(match near {
                    Some(rule) => format!("did you mean `{rule}`? (`--list` shows every rule)"),
                    None => {
                        "`--list` shows every rule; `all` and the category names also work".into()
                    }
                }),
                alternatives: Vec::new(),
                fix: near.map(|rule| Fix {
                    title: format!("replace `{name}` with `{rule}`"),
                    edits: vec![Edit {
                        start,
                        end: start + name.len(),
                        text: rule.into(),
                    }],
                    machine_applicable: false,
                }),
            });
        }
    }
}

/// Whether a comment's text is a `jailint:` directive rather than prose about one.
fn is_marker(body: &str) -> bool {
    body.trim()
        .strip_prefix("jailint:")
        .map(str::trim_start)
        .is_some_and(|rest| {
            ["allow(", "allow-file(", "platforms("]
                .iter()
                .any(|d| rest.starts_with(d))
        })
}

fn unread(start: usize, end: usize) -> Finding {
    Finding {
        start,
        end,
        message: "jailint does not read block comments, so this one does nothing".into(),
        label: None,
        help: Some("write it as a line comment: `// jailint: ...`".into()),
        alternatives: Vec::new(),
        fix: None,
    }
}

/// The rule whose name is within two edits of `name`.
fn closest(name: &str) -> Option<&'static str> {
    crate::lints::lints()
        .iter()
        .filter(|r| !r.compiler)
        .map(|r| (distance(name, r.name), r.name))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, n)| n)
}

/// Edit distance between two names (insertions, deletions and substitutions).
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();

    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];

        row[0] = i + 1;

        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];

            row[j + 1] = (diagonal + usize::from(ca != *cb))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }

    row[b.len()]
}
