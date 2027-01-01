//! `single_case_switch`: a `switch` with one case is an `if`.
//!
//! ```jai
//! if mode == {
//!     case .VERBOSE; print("loud\n");
//! }
//! ```
//!
//! reads as `if mode == .VERBOSE print("loud\n");`, and a switch that adds only a default,
//! `case; B;`, as the `else` of that `if`.
//!
//! Fires on a `switch` with a single case of one value, and nothing else but a default case.
//! `#complete` switches (which check that every member of an enum is covered), cases that end in
//! `#through`, cases listing several values and `#if` switches are left alone. The editor offers
//! the `if`; it keeps the bodies' text, so `--fix` leaves the indentation to `jaifmt`.
use jaic::ast::walk::Node;
use jaic::ast::{Case, Stmt, StmtKind as S};
use jaic::source::Span;

use super::{statement_range, suggesting};
use crate::syntax::Cx;
use crate::walk::{At, Kind, OwnCode, Rule};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "single_case_switch",
    check: super::Check::nodes::<SingleCaseSwitch>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct SingleCaseSwitch;

impl Rule for SingleCaseSwitch {
    type Code = OwnCode;

    const GENERATED: bool = false;
    const ON: &'static [Kind] = &[Kind::Switch];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let Some(s) = node.stmt() else {
            return;
        };
        let S::Switch(sw) = &s.kind else {
            return;
        };

        if sw.complete {
            return;
        }

        // The one case with a value, and the default after or before it.
        let (case, default) = match sw.cases.as_slice() {
            [c] => (c, None),
            [c, d] if d.values.is_empty() => (c, Some(d)),
            [d, c] if d.values.is_empty() => (c, Some(d)),
            _ => return,
        };
        let [value] = case.values.as_slice() else {
            return;
        };

        if case.through || default.is_some_and(|d| d.through) || body_text(cx, case).is_none() {
            return;
        }

        let subject = cx.whole_src(&sw.value).trim();
        let wanted = cx.whole_src(value).trim();
        let (_, indent) = cx.line_start(s.span.start as usize);
        let mut text = format!(
            "if {subject} == {wanted} {{\n{indent}    {}\n{indent}}}",
            body_text(cx, case).unwrap_or_default()
        );

        // `case;` with nothing to do leaves the `if` without an `else`.
        if let Some(body) = default.and_then(|d| body_text(cx, d)) {
            text.push_str(&format!(" else {{\n{indent}    {body}\n{indent}}}"));
        }

        let header = Span::new(cx.file, s.span.start as usize, sw.header.end as usize);
        let mut finding = suggesting(
            header,
            "this `switch` has a single case".into(),
            "write an `if` instead".into(),
            "rewrite as an `if`",
            vec![Edit {
                start: s.span.start as usize,
                end: s.span.end as usize,
                text,
            }],
        );

        if cx.has_comment_between(s.span.start as usize, s.span.end as usize) {
            finding.fix = None;
        }

        out.push(finding);
    }
}

/// The source of a case's statements, from the first to the last; `None` when there are none.
fn body_text<'a>(cx: &Cx<'a>, c: &Case) -> Option<&'a str> {
    let stmts: Vec<&Stmt> = c
        .body
        .iter()
        .filter(|s| !matches!(s.kind, S::Empty))
        .collect();
    let (first, last) = (stmts.first()?, stmts.last()?);
    let (start, end) = (first.span.start as usize, statement_range(cx, last.span).1);

    cx.text.get(start..end)
}
