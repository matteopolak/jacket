//! `element_count_as_bytes`: `memcpy(dest.data, values.data, values.count)` with `values` an
//! array of `s32`.
//!
//! `count` is a number of elements; `memcpy`, `memset` and `memcmp` take a number of bytes.
//! With elements wider than a byte, the call copies, clears or compares only the first part of
//! the array.
//!
//! Fires on a call of a `@TakesByteCount` procedure whose last argument is `xs.count`, where
//! `xs` is an array (fixed-size, view or resizable) of elements larger than one byte and
//! `xs.data` is another argument of the same call. Arrays of `u8`, `s8` and `bool` are left
//! alone, as is a count already scaled (`xs.count * size_of(s32)`).
use jaic::ast::walk::Node;
use jaic::ast::{Expr, ExprKind as E};
use jaic::types::TypeKind;

use super::{calls_noted, replacing};
use crate::Finding;
use crate::syntax::Cx;
use crate::walk::{At, Kind, Rule, Typed};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "element_count_as_bytes",
    check: super::Check::nodes::<ElementCountAsBytes>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ElementCountAsBytes;

impl Rule for ElementCountAsBytes {
    type Code = Typed;

    const ON: &'static [Kind] = &[Kind::Call];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        let Some(E::Call {
            callee,
            args,
            ..
        }) = node.expr().map(|e| &e.kind)
        else {
            return;
        };
        let Some((last, rest)) = args.split_last() else {
            return;
        };

        if last.spread || last.context || !calls_noted(cx, callee, "TakesByteCount") {
            return;
        }

        let E::Member(array, member, _) = &last.value.kind else {
            return;
        };

        if member.name.as_str() != "count" {
            return;
        }

        let data_passed = rest.iter().any(|a| {
            matches!(&uncast(&a.value).kind, E::Member(base, m, _)
                if m.name.as_str() == "data" && cx.same_tokens(base, array))
        });

        if !data_passed {
            return;
        }

        let Some((elem, size)) = element(cx, array) else {
            return;
        };

        if size <= 1 {
            return;
        }

        let count = cx.src(last.value.span).trim();

        out.push(replacing(
            last.value.span,
            format!("`{count}` counts `{elem}` elements, but this argument is a number of bytes"),
            format!("multiply by the element size: `{count} * size_of({elem})`"),
            (last.value.span.end as usize, last.value.span.end as usize),
            format!(" * size_of({elem})"),
            false,
        ));
    }
}

/// The array's element type, by name, and its size in bytes.
fn element(cx: &Cx, array: &Expr) -> Option<(String, u64)> {
    let types = &cx.compiler.ty.types;
    let ty = cx.ty(array)?;
    let TypeKind::Array {
        elem, ..
    } = *types.kind(types.repr_struct(ty))
    else {
        return None;
    };

    Some((types.name(elem), types.size_of(elem)))
}

/// The value under any casts.
fn uncast(e: &Expr) -> &Expr {
    match &e.kind {
        E::Cast {
            value, ..
        } => uncast(value),
        _ => e,
    }
}
