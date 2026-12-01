//! `variadic_type_recursion`: a struct made with a variadic `..Type` parameter whose argument
//! refers back to it.
//!
//! ```jai
//! Box :: struct(types: ..Type) { first: types[0]; }
//! Tree :: Box(Leaf, Branch);
//! Branch :: struct { children: [..] *Tree; }
//! ```
//!
//! `Branch` reaches `Tree` only through a pointer, so jaic gives `Tree` a finite size. Other Jai
//! compilers report a circular dependency when the type arguments come through a variadic
//! parameter. Fixed parameters (`struct(A: Type, B: Type)`) do not have the problem.
//!
//! Fires on a top-level `Name :: Poly(args)` of a top-level struct with a `..` parameter when an
//! argument names a top-level struct whose body, directly or through other top-level structs,
//! mentions `Name`. Off by default (`compatibility`).
use jaic::ast::{Decl, ExprKind as E, StmtKind as S};
use jaic::fxhash::{HashMap, HashSet};
use jaic::intern::Sym;
use jaic::lexer::Tok;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "variadic_type_recursion",
    category: crate::config::Category::Compatibility,
    summary: "a recursive struct reached through a variadic `..Type` parameter",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    let mut structs: HashMap<Sym, &Decl> = HashMap::default();

    for s in cx.stmts {
        if let S::Decl(d) = &s.kind
            && let [name] = d.names.as_slice()
            && let Some(v) = &d.value
            && matches!(v.kind, E::Struct(..))
        {
            structs.insert(name.name, d);
        }
    }

    for s in cx.stmts {
        let S::Decl(d) = &s.kind else {
            continue;
        };
        let (Some(name), Some(value)) = (d.names.first(), &d.value) else {
            continue;
        };
        let E::Call {
            callee,
            args,
            ..
        } = &value.kind
        else {
            continue;
        };
        let E::Ident(maker) = callee.kind else {
            continue;
        };
        let variadic = structs.get(&maker).is_some_and(|m| {
            matches!(&m.value, Some(v) if matches!(&v.kind, E::Struct(lit) if lit.params.iter().any(|p| p.variadic)))
        });

        if !variadic {
            continue;
        }

        let recursive = args.iter().any(|a| {
            matches!(a.value.kind, E::Ident(arg) if structs.contains_key(&arg)
                && reaches(cx, &structs, arg, name.name))
        });

        if recursive {
            out.push(super::finding(
                name.span,
                format!(
                    "`{}` is made with a variadic `..Type` parameter and refers back to itself: other Jai compilers report a circular dependency",
                    name.name.as_str()
                ),
                Some("use fixed type parameters, or break the cycle with a named struct".into()),
            ));
        }
    }
}

/// `target` is mentioned by the struct `start`, or by a top-level struct it mentions.
fn reaches(cx: &Cx, structs: &HashMap<Sym, &Decl>, start: Sym, target: Sym) -> bool {
    let mut seen: HashSet<Sym> = HashSet::default();
    let mut pending = vec![start];

    while let Some(name) = pending.pop() {
        if !seen.insert(name) {
            continue;
        }

        let Some(d) = structs.get(&name) else {
            continue;
        };
        let first = cx.tokens.partition_point(|t| t.span.start < d.span.start);

        for t in cx.tokens[first..]
            .iter()
            .take_while(|t| t.span.end <= d.span.end)
        {
            if let Tok::Ident(id) = t.tok {
                if id == target {
                    return true;
                }

                if structs.contains_key(&id) {
                    pending.push(id);
                }
            }
        }
    }

    false
}
