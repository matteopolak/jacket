//! `pointer_overload_ambiguity`: two overloads of one name that differ only in `*$T` against `$T`.
//!
//! ```jai
//! show :: (x: $T) { ... }
//! show :: (x: *$T) { ... }
//! ```
//!
//! jaic prefers the `*$T` overload for a pointer argument. Other Jai compilers call that call
//! ambiguous, since both overloads accept a pointer. Give the overloads different names, or
//! constrain `$T` so a pointer does not match it.
//!
//! Fires on the second of two top-level procedures of the same name and parameter count whose
//! parameters have the same types except at one or more places where one is `$T` and the other
//! `*$U`. Off by default (`compatibility`).
use jaic::ast::{Expr, ExprKind as E, ProcHeader, StmtKind as S, UnOp};
use jaic::fxhash::HashMap;
use jaic::intern::Sym;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "pointer_overload_ambiguity",
    category: crate::config::Category::Compatibility,
    summary: "two overloads that differ only in `*$T` against `$T`",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    let mut seen: HashMap<Sym, Vec<&ProcHeader>> = HashMap::default();

    for s in cx.stmts {
        let S::Decl(d) = &s.kind else {
            continue;
        };

        let (
            Some(name),
            Some(Expr {
                kind: E::Proc(lit),
                ..
            }),
        ) = (d.names.first(), &d.value)
        else {
            continue;
        };

        if d.names.len() != 1 {
            continue;
        }

        let earlier = seen.entry(name.name).or_default();

        if earlier
            .iter()
            .any(|h| differ_by_pointer(cx, h, &lit.header))
        {
            out.push(super::finding(
                name.span,
                format!(
                    "`{}` has overloads that differ only in `*$T` against `$T`: other Jai compilers call a pointer argument ambiguous",
                    name.name.as_str()
                ),
                Some("give the overloads different names".into()),
            ));
        }

        earlier.push(&lit.header);
    }
}

/// Same parameter types, except where one is `$T` and the other `*$U`, at least once.
fn differ_by_pointer(cx: &Cx, a: &ProcHeader, b: &ProcHeader) -> bool {
    if a.params.len() != b.params.len() {
        return false;
    }

    let mut differs = false;

    for (p, q) in a.params.iter().zip(&b.params) {
        let (Some(x), Some(y)) = (&p.ty, &q.ty) else {
            return false;
        };

        if p.variadic != q.variadic || cx.src(x.span).trim() == cx.src(y.span).trim() {
            continue;
        }

        if plain(x) && pointer_to_poly(y) || pointer_to_poly(x) && plain(y) {
            differs = true;
        } else {
            return false;
        }
    }

    differs
}

fn plain(e: &Expr) -> bool {
    matches!(
        e.kind,
        E::PolyVar {
            baked: false,
            ..
        }
    )
}

fn pointer_to_poly(e: &Expr) -> bool {
    matches!(&e.kind, E::Unary(UnOp::Star, inner) if plain(inner))
}
