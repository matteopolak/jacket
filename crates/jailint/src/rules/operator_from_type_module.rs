//! `operator_from_type_module`: an operator whose overload is visible only through its operand's type.
//!
//! ```jai
//! Math :: #import "Math";
//!
//! sum :: (u: Math.Vector2, v: Math.Vector2) -> Math.Vector2 {
//!     return u + v;
//! }
//! ```
//!
//! jaic finds an operator's overloads where the expression is written and also beside each
//! operand's type, in the module that declares the type. Other Jai compilers look only at the
//! first, so `u + v` above does not build there: `Math` is imported under a name, which does not
//! bring its operators into scope. Import the module without a name (`#import "Math";`), `using`
//! it, or call the overload by name (`Math.operator +(u, v)`).
//!
//! Fires on each operator use that calls such an overload: binary and unary operators,
//! indexing, and compound assignment. In a generic procedure or macro it fires once, at the
//! operator in the body, however many types the procedure is used with; code that is never
//! instantiated is not checked. The finding names the module that reaches the overload: a
//! namespaced import in scope that declares it, else the module that declares it. Off by
//! default (`compatibility`). No fix: the spelling depends on how the module is imported.
use jaic::ast::walk::walk;
use jaic::fxhash::HashSet;
use jaic::source::Span;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "operator_from_type_module",
    category: crate::config::Category::Compatibility,
    summary: "an operator whose overload is visible only through its operand's type",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let Some(facts) = cx.compiler.ed.facts() else {
        return;
    };

    if cx.generated() {
        return;
    }

    let mut seen: HashSet<Span> = HashSet::default();
    let mut visit = |span: Span, out: &mut Vec<Finding>| {
        let Some(home) = facts.operator_home(span) else {
            return;
        };

        if !seen.insert(span) {
            return;
        }

        let op = home.operator.as_str();
        let module = &home.module;
        let args = match home.arity {
            1 => "a",
            2 => "a, b",
            _ => "..",
        };

        out.push(super::finding(
            span,
            format!(
                "`operator {op}` is found only through `{module}`, the module of its operand's type: other Jai compilers look only at what is visible here"
            ),
            Some(format!(
                "import `{module}` without a name, `using {module};` it, or call `{module}.operator {op}({args})`"
            )),
        ));
    };

    for stmts in
        std::iter::once(cx.stmts).chain(cx.checked_procs().map(|p| p.body.stmts.as_slice()))
    {
        let mut spans = Vec::new();

        walk(stmts, &mut |n, _| {
            spans.push(match (n.expr(), n.stmt()) {
                (Some(e), _) => e.span,
                (_, Some(s)) => s.span,
                _ => return true,
            });
            true
        });

        for span in spans {
            visit(span, out);
        }
    }
}
