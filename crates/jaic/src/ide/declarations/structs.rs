//! Which structs a declaration made, so an edit finds the ones it makes again.
use crate::ast;
use crate::fxhash::HashMap;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, Value};
use crate::source::Span;
use crate::types::{StructId, TypeKind};

impl Compiler {
    /// The entity of `made` that declares struct `s`, or the struct it is written inside (the
    /// anonymous union of the members of a tagged union is part of the struct of the declaration
    /// around it).
    pub(super) fn ide_struct_declared_by(
        &self,
        s: StructId,
        made: &HashMap<StructId, EntityId>,
    ) -> Option<EntityId> {
        if let Some(&id) = made.get(&s) {
            return Some(id);
        }

        let at = self.ty.types.struct_info(s).span;

        made.iter()
            .filter(|(outer, _)| {
                let around = self.ty.types.struct_info(**outer).span;

                at != Span::NONE
                    && around.file == at.file
                    && around.start <= at.start
                    && at.end <= around.end
            })
            .min_by_key(|(outer, _)| {
                let around = self.ty.types.struct_info(**outer).span;

                around.end - around.start
            })
            .map(|(_, &id)| id)
    }

    /// The structs written inside `span`: the one a declaration makes and those it makes of its
    /// own text (an anonymous union of the members of a tagged union), whose members are laid
    /// out under an owner each.
    pub(crate) fn ide_structs_within(&self, span: Span) -> Vec<StructId> {
        (0..self.ty.types.structs.len())
            .map(|i| StructId(i as u32))
            .filter(|&s| {
                let at = self.ty.types.struct_info(s).span;

                at.file == span.file && span.start <= at.start && at.end <= span.end
            })
            .collect()
    }

    /// Whether the declaration of `id` is a struct written out (`Item :: struct { ... }`), not a
    /// name that only stands for one (`T` bound to it in an instance, an alias).
    fn ide_writes_struct(&self, id: EntityId) -> bool {
        matches!(
            &self.entity(id).kind,
            EntityKind::Decl { decl, .. }
                if matches!(decl.value.get_parsed().map(|v| &v.kind), Some(ast::ExprKind::Struct(_)))
        )
    }

    /// The entity whose declaration made each struct: not a name that only stands for it, which
    /// has no declaration of the struct to make again.
    pub(super) fn ide_structs_made(&self) -> HashMap<StructId, EntityId> {
        (0..self.ns.entities.len() as u32)
            .map(EntityId)
            .filter_map(|id| match &self.entity(id).state {
                EntityState::Done(Resolved::Const {
                    value: Value::Type(t),
                    ..
                }) if self.ide_writes_struct(id) => match *self.ty.types.kind(*t) {
                    TypeKind::Struct(s) => Some((s, id)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}
