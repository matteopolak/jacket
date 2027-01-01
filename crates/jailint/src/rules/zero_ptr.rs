//! `zero_ptr`: `cast(*T) 0` is `null`.
//!
//! A null pointer has a name. Casting the number `0` to a pointer type says the same thing the
//! long way, and hides it from a search for `null`.
//!
//! Fires on `cast(*T) 0` (and `0x0`, `0b0`), with no cast modifier. `null` converts to every
//! pointer type, so the editor offers it; `--fix` leaves it, since in `p := cast(*u8) 0;` the
//! cast also gives `p` its type. Generated files are left alone.
use jaic::ast::walk::Node;
use jaic::ast::{CastFlags, ExprKind as E, UnOp};

use super::suggesting;
use crate::walk::{At, Kind, Rule, Written};
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "zero_ptr",
    check: super::Check::nodes::<ZeroPtr>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ZeroPtr;

impl Rule for ZeroPtr {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::Expr];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let Some(e) = node.expr() else {
            return;
        };

        if let E::Cast {
            ty: Some(ty),
            value,
            flags,
            form: _,
        } = &e.kind
            && *flags == CastFlags::default()
            && matches!(ty.kind, E::Unary(UnOp::Star, _))
            && matches!(&value.kind, E::Int(v, ..) if v.get() == 0)
        {
            out.push(suggesting(
                e.span,
                format!("`{}` is a null pointer", cx.src(e.span)),
                "write `null`".into(),
                "write `null`",
                vec![Edit {
                    start: e.span.start as usize,
                    end: e.span.end as usize,
                    text: "null".into(),
                }],
            ));
        }
    }
}
