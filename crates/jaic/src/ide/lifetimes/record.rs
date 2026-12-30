//! The events a body's lowering records as it goes: branches, loops, stores and views.
use super::LifetimeEvent;
use crate::ir::{self, Val};
use crate::sema::lower::FnCtx;
use crate::source::Span;
use crate::types::TypeId;

impl FnCtx {
    pub(crate) fn lifetime_branch(
        &mut self,
        condition: Val,
        span: Span,
        then_block: ir::BlockId,
        else_block: ir::BlockId,
    ) {
        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                LifetimeEvent::Branch {
                    condition,
                    span,
                    then_block: then_block.0 as usize,
                    else_block: else_block.0 as usize,
                },
            );
        }
    }

    pub(crate) fn lifetime_iterator_copy(&mut self, place: Val, ty: TypeId) {
        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                LifetimeEvent::IteratorCopy {
                    place,
                    ty,
                },
            );
        }
    }

    /// Collection-loop metadata at the body entry (`element`) or its step edge (`None`).
    pub(crate) fn lifetime_iteration(
        &mut self,
        region: (Val, TypeId),
        cursor: (Val, crate::intern::Sym, crate::intern::Sym),
        reverse: bool,
        span: Span,
        element: Option<(Val, TypeId, Val)>,
    ) {
        if self.type_only {
            return;
        }

        let Some(record) = &mut self.lifetimes else {
            return;
        };

        if let Some((result, result_ty, subscript)) = element {
            record.elements.insert(result, region);
            record.push(
                self.b.current,
                LifetimeEvent::Index {
                    base: region.0,
                    base_ty: region.1,
                    result,
                    result_ty,
                    subscript,
                    index: None,
                },
            );
        }

        record.push(
            self.b.current,
            LifetimeEvent::Iteration {
                region: region.0,
                ty: region.1,
                index: cursor.0,
                name: cursor.1,
                index_name: cursor.2,
                reverse,
                span,
                advance: element.is_none(),
            },
        );
    }

    pub(crate) fn lifetime_store(&mut self, place: Val, value: Val, ty: TypeId, span: Span) {
        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                LifetimeEvent::Store {
                    place,
                    value,
                    ty,
                    span,
                    constant: None,
                },
            );
        }
    }

    pub(crate) fn lifetime_view(
        &mut self,
        value: Val,
        source: Val,
        from: TypeId,
        to: TypeId,
        span: Span,
    ) {
        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                LifetimeEvent::View {
                    value,
                    source,
                    from,
                    to,
                    span,
                },
            );
        }
    }

    pub(crate) fn lifetime_copy(&mut self, value: Val, source: Val) {
        if value == source {
            return;
        }

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                LifetimeEvent::Copy {
                    value,
                    source,
                },
            );
        }
    }
}
