//! Pointer and logical-element lifetime checks over the selected semantic CFG.
use crate::Finding;
use crate::syntax::Cx;

pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "pointer_lifetime",
    check,
    scope: super::Scope::Procedure,
};

fn check(cx: &Cx, out: &mut Vec<Finding>) {
    out.extend(
        super::lifetime_cfg::findings(cx)
            .pointer_lifetime
            .iter()
            .cloned(),
    );
}
