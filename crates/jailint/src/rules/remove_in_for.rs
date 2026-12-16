//! Selected collection-loop mutation analysis.
use crate::{Finding, syntax::Cx};

pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "remove_in_for",
    category: crate::config::Category::Correctness,
    summary: "removing from an array while a `for` walks it forward",
    check,
    scope: super::Scope::Procedure,
    fades: false,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    out.extend(super::lifetime_cfg::findings(cx).remove_in_for.iter().cloned());
}
