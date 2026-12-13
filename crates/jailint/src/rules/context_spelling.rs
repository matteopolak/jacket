//! `context_spelling`: `Context` as the context's type, the older spelling of `#Context`.
//!
//! ```jai
//! saved: Context;
//! ```
//!
//! `Context` still names the context's type when no declaration called `Context` is in scope,
//! but `#Context` says what it is, and cannot be taken over by a `Context` that a later
//! import brings in.
//!
//! Fires on each `Context` that no declaration provides. A `Context` the program declares or
//! imports is left alone. `--fix` writes `#Context`.
use jaic::intern::Sym;
use jaic::lexer::{P, Tok};

use crate::syntax::Cx;
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "context_spelling",
    category: crate::config::Category::Style,
    summary: "`Context` where `#Context` names the context's type",
    check,
    scope: super::Scope::File,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let context = Sym::intern("Context");

    for (i, t) in cx.tokens.iter().enumerate() {
        if !matches!(t.tok, Tok::Ident(name) if name == context) {
            continue;
        }

        // `a.Context` is a member, not the type.
        if i > 0 && matches!(cx.tokens[i - 1].tok, Tok::Punct(P::Dot)) {
            continue;
        }

        if !cx.entities(t.span).is_empty() || cx.generated() {
            continue;
        }

        let start = t.span.start as usize;
        let end = t.span.end as usize;

        out.push(Finding {
            secondary: Vec::new(),
            start,
            end,
            message: "`Context` is the older spelling of `#Context`".into(),
            label: None,
            help: Some("write `#Context`".into()),
            fix: Some(Fix {
                title: "write `#Context`".into(),
                edits: vec![Edit {
                    start,
                    end,
                    text: "#Context".into(),
                }],
                machine_applicable: true,
            }),
        });
    }
}
