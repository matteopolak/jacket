//! `autocast_in_arg`: `xx` written as an argument of a call.
//!
//! ```jai
//! draw(xx width, xx height);
//! ```
//!
//! The call site now depends on the parameter types: changing `draw` to take `float` instead of
//! `s32` changes what `xx` does at every call, and nothing there says so. Passing `cast(s32)
//! width` (or converting before the call) keeps the conversion visible where it happens.
//!
//! Fires on an `xx` that is directly an argument of a call; other uses of `xx` belong to
//! `autocast_used`. When the compiler resolved the cast, the message names both types and the
//! editor offers `cast(T)` for plain `xx`; it is not applied by `--fix`. Off by default
//! (`allow`): `xx` in arguments is idiomatic Jai, especially for C APIs.
use jaic::ast::walk::Node;

use super::autocast_used::{autocast, report};
use crate::Finding;
use crate::walk::{At, Kind, Rule, Written};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "autocast_in_arg",
    check: super::Check::nodes::<AutocastInArg>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct AutocastInArg;

impl Rule for AutocastInArg {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::Expr];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        if let Some((e, true)) = autocast(at.cx, node, at.up) {
            out.push(report(at.cx, e, "leaves the target type to the parameter"));
        }
    }
}
