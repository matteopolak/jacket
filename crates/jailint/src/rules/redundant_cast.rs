//! `redundant_cast`: a cast to the type the value already has.
//!
//! `cast(s32) n` where `n: s32`, or `x: u8 = xx y` where `y: u8`. The cast does nothing and
//! makes the reader look for a conversion that is not there.
//!
//! Type aliases can hide a difference that only shows on another platform (`c_long` is `s64`
//! here and `s32` on Windows), so equal types are not enough: the value must be a variable
//! or parameter declared with the very same type spelling as the cast's (`int` and `s64`,
//! `float` and `float32` count as the same), or another cast to that spelling. Polymorphic
//! bodies, macros and cast modifiers (`,trunc`, `,no_check`, `,force`) are left alone.
use jaic::ast::walk::{Node, walk};
use jaic::ast::{Expr, ExprKind as E, StmtKind as S};
use jaic::fxhash::HashMap;
use jaic::source::Span;

use crate::syntax::Cx;
use crate::syntax::Recorded;
use crate::walk::{At, Kind, Rule, Typed};
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "redundant_cast",
    check: super::Check::nodes::<RedundantCast>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct RedundantCast {
    /// [`declared_types`] of the file, worked out at the first node.
    spelled: Option<HashMap<Span, String>>,
}

impl Rule for RedundantCast {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Expr, Kind::Decl];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let spelled = self.spelled.get_or_insert_with(|| declared_types(cx));

        match node {
            Node::Expr(e) => {
                if let E::Cast {
                    ty: Some(t),
                    value,
                    flags,
                    form: _,
                } = &e.kind
                    && *flags == jaic::ast::CastFlags::default()
                    && let Some(c) = cx.compiler.cast_fact(e.span)
                    && !c.conflicting
                    && !c.from_constant
                    && c.target == c.from
                    && spelling(cx, value, spelled).is_some_and(|s| same(&s, cx.src(t.span)))
                {
                    report(cx, e, cx.src(t.span), &without(cx, t.span, value), out);
                }
            }
            Node::Stmt(s) => {
                // `x: T = xx v;`
                if let S::Decl(d) = &s.kind
                    && let (Some(t), Some(v)) = (&d.ty, d.value.get())
                    && let E::Cast {
                        ty: None,
                        value,
                        flags,
                        form: _,
                    } = &v.kind
                    && *flags == jaic::ast::CastFlags::default()
                    && let Some(c) = cx.compiler.cast_fact(v.span)
                    && !c.conflicting
                    && !c.from_constant
                    && c.target == c.from
                    && spelling(cx, value, spelled).is_some_and(|s| same(&s, cx.src(t.span)))
                {
                    report(cx, v, cx.src(t.span), cx.whole_src(&**value), out);
                }
            }
        }
    }
}

/// What replaces a cast to the type at `ty`, however it is spelled (`cast(T) x`,
/// `x.(T)`, `cast(T, x)`): the value, with its parentheses.
fn without(cx: &Cx, ty: Span, value: &Expr) -> String {
    let text = cx.whole_src(value);
    // `cast(T) x` takes what follows the whole expression as `x`'s; the other forms do not.
    let prefix =
        value.span.start >= ty.end && cx.text[ty.end as usize..].trim_start().starts_with(')');

    // A `cast(T) y` left where a self-contained form stood needs parentheses of its own.
    if !prefix && matches!(value.kind, E::Cast { .. }) && text.starts_with("cast") {
        format!("({text})")
    } else {
        text.to_string()
    }
}

fn report(cx: &Cx, cast: &Expr, ty: &str, rest: &str, out: &mut Vec<Finding>) {
    let help = "remove the cast".to_string();

    out.push(Finding {
        secondary: Vec::new(),
        start: cast.span.start as usize,
        end: cast.span.end as usize,
        message: format!(
            "`{}` is already `{}`",
            cx.src(value_of(cast).span).trim(),
            ty.trim()
        ),
        label: None,
        help: Some(help.clone()),
        fix: Some(Fix {
            title: help,
            edits: vec![Edit {
                start: cast.span.start as usize,
                end: cast.span.end as usize,
                text: rest.to_string(),
            }],
            machine_applicable: true,
        }),
        strict: false,
    });
}

fn value_of(cast: &Expr) -> &Expr {
    match &cast.kind {
        E::Cast {
            value, ..
        } => value,
        _ => cast,
    }
}

/// Two type spellings name the same type on every platform.
fn same(a: &str, b: &str) -> bool {
    let norm = |t: &str| {
        let t: String = t.split_whitespace().collect();

        match t.as_str() {
            "int" => "s64".to_string(),
            "float" => "float32".to_string(),
            _ => t,
        }
    };
    norm(a) == norm(b)
}

/// How the type of `value` is written where it is declared.
fn spelling(cx: &Cx, value: &Expr, spelled: &HashMap<Span, String>) -> Option<String> {
    match &value.kind {
        E::Ident(..) => {
            let ents = cx.entities(value.span);
            let first = *ents.first()?;
            let span = cx.compiler.entity(first).span;

            // Every entity (one per instance) must come from the same declaration.
            if ents.iter().any(|&e| cx.compiler.entity(e).span != span) {
                return None;
            }

            spelled.get(&span).cloned()
        }
        E::Cast {
            ty: Some(t),
            flags,
            ..
        } if *flags == jaic::ast::CastFlags::default() => Some(cx.src(t.span).to_string()),
        _ => None,
    }
}

/// Declared types of the file's locals (by name span) and parameters (by declaration span).
fn declared_types(cx: &Cx) -> HashMap<Span, String> {
    let mut out = HashMap::default();

    for p in &cx.procs {
        for param in &p.header.params {
            if let Some(t) = &param.ty
                && !param.variadic
            {
                out.insert(param.span, cx.src(t.span).to_string());
            }
        }

        walk(&p.body.stmts, &mut |n, _| {
            if let Some(s) = n.stmt()
                && let S::Decl(d) = &s.kind
                && let Some(t) = &d.ty
            {
                for name in &d.names {
                    out.insert(name.span, cx.src(t.span).to_string());
                }
            }

            true
        });
    }

    out
}
