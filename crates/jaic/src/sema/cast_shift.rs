//! `cast(u16) low << 8`: a cast binds more loosely than a shift in Jai, so the shift happens in
//! the operand's own type, before the cast widens it.
//!
//! The warning fires when the operand of an explicit integer cast has an unparenthesized `<<` on
//! its left spine and the operand's integer type is narrower than the cast's target. Parenthesizing
//! either side (`(cast(u16) low) << 8`, `cast(u16) (low << 8)`) says which order was meant.
use super::{Compiler, Result, Span, TypeId, ast};
use crate::ast::{BinOp, ExprKind as E};
use crate::diagnostics::{Code, Diagnostic};

/// Whether an unparenthesized shift left sits at the start of `e`'s chain of bitwise operators:
/// the part of `e` that the cast's operand evaluates first.
pub(super) fn starts_with_shift(e: &ast::Expr) -> bool {
    if e.parenthesized() {
        return false;
    }

    match &e.kind {
        E::Binary(BinOp::Shl, ..) => true,
        E::Binary(
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shr | BinOp::ShrLogical,
            left,
            _,
        ) => starts_with_shift(left),
        _ => false,
    }
}

impl Compiler {
    /// A mismatch inside `cast(T) a | b` is surprising when `a` alone was meant: say that the cast
    /// covers the whole bitwise expression.
    pub(in crate::sema) fn say_what_cast_covers<T>(
        &self,
        checked: Result<T>,
        cast: Span,
        target: Option<TypeId>,
        value: &ast::Expr,
    ) -> Result<T> {
        let (mut error, target) = match (checked, target) {
            (Err(error), Some(target)) => (error, target),
            (checked, _) => return checked,
        };
        let E::Binary(op @ (BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor), left, _) = &value.kind
        else {
            return Err(error);
        };

        if value.parenthesized() || left.parenthesized() || error.code != Code::TypeMismatch {
            return Err(error);
        }

        let op = match op {
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            _ => "^",
        };
        let to = self.ty.types.name(target);
        let (whole, first) = (value.extent(), left.extent());
        let text = &self.src.sources.get(whole.file).text;
        let (Some(whole), Some(first)) = (
            text.get(whole.start as usize..whole.end as usize),
            text.get(first.start as usize..first.end as usize),
        ) else {
            return Err(error);
        };

        error.notes.push((
            cast,
            format!(
                "the first `cast({to})` converts all of `{whole}`, since a cast binds more loosely than `{op}`; to convert only `{first}`, write `(cast({to}) {first}) {op} ...`"
            ),
        ));

        Err(error)
    }

    /// Warns for `cast(target) value` when `value` is a shift done in a type narrower than
    /// `target`. `operand` is the type `value` had before the cast.
    pub(in crate::sema) fn warn_cast_shift_precedence(
        &mut self,
        span: Span,
        value: &ast::Expr,
        operand: TypeId,
        target: TypeId,
    ) {
        if !starts_with_shift(value) {
            return;
        }

        let types = &self.ty.types;
        let (Some((narrow, _)), Some((wide, _))) =
            (types.int_info(operand), types.int_info(target))
        else {
            return;
        };

        if narrow >= wide {
            return;
        }

        let from = types.name(operand);
        let to = types.name(target);

        self.warn(
            Diagnostic::new(
                Code::CastShiftPrecedence,
                span,
                format!("this shifts in `{from}` before casting to `{to}`, so bits shifted past `{from}` are lost"),
            )
            .with_label("a cast binds more loosely than a shift")
            .with_help(format!(
                "widen first with `(cast({to}) value) << count`, or write `cast({to}) (value << count)` to keep the narrow shift"
            )),
        );
    }
}
