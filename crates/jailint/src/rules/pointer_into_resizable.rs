//! The established resizable-array rule, backed by the selected semantic lifetime CFG.
use crate::{Finding, syntax::Cx};

pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "pointer_into_resizable",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    out.extend(
        super::lifetime_cfg::findings(cx)
            .pointer_into_resizable
            .iter()
            .cloned(),
    );
}
