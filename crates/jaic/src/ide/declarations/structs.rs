//! Which structs a declaration made, so an edit finds the ones it makes again.
use crate::ast;
use crate::fxhash::{HashMap, HashSet};
use crate::ide::Owner;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, Value};
use crate::source::Span;
use crate::types::{StructId, TypeId, TypeKind};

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

    /// Takes the instances of polymorphic structs made for the type `id` declares (`Help(Cli)`
    /// for `Cli`) out of the compile's tables, and those made with them, and returns their
    /// structs. They are keyed by the type, so nothing asks for them again, and what laying them
    /// out, or binding their parameters, recorded is not what a fresh check leaves.
    pub(super) fn ide_forget_instances_made_for(&mut self, id: EntityId) -> Vec<StructId> {
        let EntityState::Done(Resolved::Const {
            value: Value::Type(t),
            ..
        }) = self.entity(id).state
        else {
            return Vec::new();
        };
        let mut gone = vec![t];
        let mut instances = Vec::new();
        let mut structs = Vec::new();

        for at in 0.. {
            let Some(&t) = gone.get(at) else {
                break;
            };

            for ps in &mut self.ty.poly_structs {
                let keys: Vec<_> = ps
                    .instances
                    .iter()
                    .filter(|(key, _)| key.iter().any(|k| k.mentions(t)))
                    .map(|(key, &instance)| (key.clone(), instance))
                    .collect();

                for (key, instance) in keys {
                    ps.instances.remove(&key);
                    gone.push(instance);
                    instances.push(instance);

                    if let TypeKind::Struct(s) = *self.ty.types.kind(instance) {
                        structs.push(s);
                    }
                }
            }
        }

        for instance in self.ide_instances_asked_only_by(&structs) {
            for ps in &mut self.ty.poly_structs {
                ps.instances.retain(|_, &mut t| t != instance);
            }

            instances.push(instance);

            if let TypeKind::Struct(s) = *self.ty.types.kind(instance) {
                structs.push(s);
            }
        }

        self.ide_forget_references_to_members(&instances);
        structs
    }

    /// The instances that laying out `gone` asked for, directly or through each other, and that
    /// nothing else asks for (`Help(Serve)`, which only a member of a `Help(Cli)` names): a
    /// check of the text as it is now does not make them.
    fn ide_instances_asked_only_by(&mut self, gone: &[StructId]) -> Vec<TypeId> {
        let mut layouts: HashMap<StructId, TypeId> = HashMap::default();

        for ps in &self.ty.poly_structs {
            for &t in ps.instances.values() {
                if let TypeKind::Struct(s) = *self.ty.types.kind(t) {
                    layouts.insert(s, t);
                }
            }
        }

        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        // What the gone ones asked for, and what those ask for in turn.
        let mut candidates: Vec<TypeId> = Vec::new();
        let mut owners: Vec<StructId> = gone.to_vec();

        for at in 0.. {
            let Some(&s) = owners.get(at) else {
                break;
            };

            for t in facts.struct_instances.of(Owner::Layout(s)) {
                if let TypeKind::Struct(asked) = *self.ty.types.kind(t)
                    && layouts.contains_key(&asked)
                    && !gone.contains(&asked)
                    && !candidates.contains(&t)
                {
                    candidates.push(t);
                    owners.push(asked);
                }
            }
        }

        // One asked from outside them stays, and so does what it asks for.
        let asked_by =
            |t: TypeId, by: &dyn Fn(Owner) -> bool| facts.struct_instances.owners_of(&t).any(by);
        let outside = |owner: Owner| match owner {
            Owner::Layout(s) => !owners.contains(&s),
            _ => true,
        };
        let mut kept: Vec<TypeId> = candidates
            .iter()
            .copied()
            .filter(|&t| asked_by(t, &outside))
            .collect();

        for at in 0.. {
            let Some(&t) = kept.get(at) else {
                break;
            };
            let TypeKind::Struct(s) = *self.ty.types.kind(t) else {
                continue;
            };

            for asked in facts.struct_instances.of(Owner::Layout(s)) {
                if candidates.contains(&asked) && !kept.contains(&asked) {
                    kept.push(asked);
                }
            }
        }

        candidates.retain(|t| !kept.contains(t));
        candidates
    }

    /// Takes back the references to what the scopes of `types` declare (the parameters and
    /// constants of an instance that is gone), whoever recorded them: binding the parameters is
    /// recorded for all instances of a polymorphic struct together.
    fn ide_forget_references_to_members(&mut self, types: &[TypeId]) {
        let members: HashSet<EntityId> = types
            .iter()
            .flat_map(|&t| self.struct_scopes_of(t))
            .flat_map(|scope| self.scope_all_names(scope).values())
            .flat_map(|ids| ids.iter().copied())
            .collect();

        if members.is_empty() {
            return;
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.retract_references_to(&members);
        }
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
