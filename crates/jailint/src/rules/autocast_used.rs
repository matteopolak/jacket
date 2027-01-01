//! `autocast_used`: `xx`, the automatic cast, outside a call's arguments.
//!
//! ```jai
//! small: u8 = xx big;
//! return xx count;
//! ```
//!
//! `xx` picks the target type from the context, so the line does not say what the value is
//! converted to, and changing the type on the left silently changes the conversion on the
//! right. `cast(u8) big` says it where it happens. A project that wants every conversion
//! spelled out turns this on together with `autocast_in_arg`, which reports `xx` written as an
//! argument.
//!
//! Fires on every `xx` that is not directly an argument of a call. When the compiler resolved
//! the cast, the message names both types and the editor offers `cast(T)` for plain `xx`; it is
//! not applied by `--fix`. Off by default (`allow`): `xx` is idiomatic Jai.
use jaic::ast::walk::Node;
use jaic::ast::{CastFlags, Expr, ExprKind as E};

use crate::syntax::Cx;
use crate::syntax::Recorded;
use crate::walk::{At, Kind, Rule, Written};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "autocast_used",
    check: super::Check::nodes::<AutocastUsed>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct AutocastUsed;

impl Rule for AutocastUsed {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::Expr];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        if let Some((e, false)) = autocast(at.cx, node, at.up) {
            out.push(report(at.cx, e, "leaves the target type to the context"));
        }
    }
}

/// `node`, under `up`, is an `xx`: it, and whether it is directly a call argument.
pub(super) fn autocast<'a>(cx: &Cx, node: Node<'a>, up: &[Node<'a>]) -> Option<(&'a Expr, bool)> {
    let Node::Expr(e) = node else {
        return None;
    };

    if !matches!(
        &e.kind,
        E::Cast {
            ty: None,
            ..
        }
    ) || !cx.src(e.span).starts_with("xx")
    {
        return None;
    }

    let as_argument = matches!(
        up.last(),
        Some(Node::Expr(Expr { kind: E::Call { args, .. }, .. }))
            if args.iter().any(|a| a.value.span == e.span)
    );

    Some((e, as_argument))
}

/// A finding for the `xx` at `e`.
pub(super) fn report(cx: &Cx, e: &Expr, what: &str) -> Finding {
    let types = &cx.compiler.ty.types;
    let known = cx
        .compiler
        .cast_fact(e.span)
        .filter(|c| !c.conflicting && !c.from_constant);
    let Some(c) = known else {
        return super::finding(
            jaic::source::Span::new(cx.file, e.span.start as usize, e.span.start as usize + 2),
            format!("`xx` {what}"),
            Some("write `cast(T)` with the type you mean".into()),
        );
    };
    let target = types.name(c.target);
    let message = format!("`xx` {what} (`{}` to `{target}`)", types.name(c.from));
    let help = format!("write `cast({target})` to say so");
    let plain = matches!(&e.kind, E::Cast { flags, .. } if *flags == CastFlags::default())
        && !target.contains(' ');
    let span = jaic::source::Span::new(cx.file, e.span.start as usize, e.span.start as usize + 2);

    if plain {
        super::suggesting(
            span,
            message,
            help.clone(),
            help,
            vec![Edit {
                start: e.span.start as usize,
                end: e.span.start as usize + 2,
                text: format!("cast({target})"),
            }],
        )
    } else {
        super::finding(span, message, Some(help))
    }
}
