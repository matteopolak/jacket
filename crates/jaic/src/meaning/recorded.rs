use crate::ide::{IdeCast, IdeExprFact};
use crate::sema::{Compiler, EntityId};
use crate::source::Span;
use crate::types::TypeId;

/// Lookups on the compiler's records.
pub trait Recorded {
    /// What the compiler recorded for the expression at `span`, or `None` when it did not check it.
    fn expr_fact(&self, span: Span) -> Option<IdeExprFact>;

    /// What the compiler recorded for the cast at `span`, or `None` when it did not check it.
    fn cast_fact(&self, span: Span) -> Option<IdeCast>;

    /// Whether the compiler saw `e` referred to. `false` without lint facts.
    fn is_used(&self, e: EntityId) -> bool;

    /// Whether `e` is a local whose declaration failed to check: the compiler declared it as a
    /// stand-in, so nothing it recorded about the local is a finding.
    fn failed_to_check(&self, e: EntityId) -> bool;

    /// The type of the expression at `span`, when every check of it agreed.
    fn type_at(&self, span: Span) -> Option<TypeId> {
        self.expr_fact(span)
            .filter(|f| !f.conflicting)
            .map(|f| f.ty)
    }
}

impl Recorded for Compiler {
    fn expr_fact(&self, span: Span) -> Option<IdeExprFact> {
        self.ed.facts()?.expr(span)
    }

    fn cast_fact(&self, span: Span) -> Option<IdeCast> {
        self.ed.facts()?.cast(span)
    }

    fn is_used(&self, e: EntityId) -> bool {
        match self.ed.facts() {
            Some(i) => i.used.contains(&e),
            None => self.marked_used(e),
        }
    }

    fn failed_to_check(&self, e: EntityId) -> bool {
        self.ed
            .facts()
            .is_some_and(|i| i.failed_locals.contains(&e))
    }
}
