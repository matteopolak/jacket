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
//! Fires on each `Context` the compiler resolved to the context's type. A `Context` the program
//! declares or imports is left alone, and so is one in code the compiler did not check, which
//! says nothing about what the name means. `--fix` writes `#Context`.
use jaic::ide::IdeWhat;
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
    fades: false,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let Some(facts) = cx.compiler.ed.facts() else {
        return;
    };

    if facts.untrusted {
        return;
    }

    let context = Sym::intern("Context");

    for (i, t) in cx.tokens.iter().enumerate() {
        if !matches!(t.tok, Tok::Ident(name) if name == context) {
            continue;
        }

        // `a.Context` is a member, not the type.
        if i > 0 && matches!(cx.tokens[i - 1].tok, Tok::Punct(P::Dot)) {
            continue;
        }

        // Only a name the compiler resolved to the context's own type: a declaration named
        // `Context` or a use of one is left alone, and so is a name in code the compiler did
        // not check, which says nothing about what it means.
        let refs = facts.refs_at(cx.file, t.span.start);
        let context_type = cx.compiler.ty.context_type;
        let names_context = |r: &&jaic::ide::IdeRef| {
            !r.decl
                && r.alias.is_none()
                && matches!(&r.what, IdeWhat::Type(ty) if Some(*ty) == context_type)
        };

        if !refs.iter().any(names_context)
            || refs.iter().any(|r| !names_context(r))
            || cx.generated()
        {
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
