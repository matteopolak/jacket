//! What goes with a declaration that an edit takes away: the entities it made, the procedures
//! written in its text, and what the editor recorded for them.
use crate::diagnostics::Diagnostic;
use crate::ide::Owner;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Value};
use crate::source::{FileId, Span};
use crate::types::{StructId, TypeKind};

impl Compiler {
    /// The entities of `file` declared by the declaration at `span`.
    pub(super) fn ide_declared_by(&self, file: FileId, span: Span) -> Vec<EntityId> {
        let Some(scopes) = self.ide_declaring_scopes(self.ide_origin_file(file)) else {
            return Vec::new();
        };
        let mut found = Vec::new();

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                for &id in ids {
                    if let EntityKind::Decl {
                        decl, ..
                    } = &self.entity(id).kind
                        && decl.span == span
                        && !found.contains(&id)
                    {
                        found.push(id);
                    }
                }
            }
        }

        found.sort_by_key(|id| id.0);
        found
    }

    /// Takes back the procedures written inside the text that goes (those in its body, and the
    /// instances of them), which the compile keeps in its tables with the text gone.
    pub(in crate::ide) fn ide_forget_procs_within(
        &mut self,
        span: Span,
        errors: &mut Vec<Diagnostic>,
        used: &mut Vec<ProcId>,
    ) {
        let inside: Vec<ProcId> = self
            .pr
            .ids()
            .filter(|&id| {
                let p = self.proc(id).span;

                p.file == span.file && span.start <= p.start && p.end <= span.end
            })
            .collect();

        // Calls in that text are where instances were asked for; a body that was replaced has a
        // text of its own.
        let bodies: Vec<Span> = inside
            .iter()
            .filter_map(|&id| self.proc(id).lit.body_span())
            .filter(|body| body.file != span.file)
            .collect();

        for text in std::iter::once(span).chain(bodies) {
            self.ide_unplace_instances(text);
        }

        let mut gone: Vec<ProcId> = Vec::new();

        if let Some(facts) = self.ed.facts_mut() {
            for p in inside {
                errors.extend(facts.errors_of(Owner::Body(p)));
                errors.extend(facts.errors_of(Owner::Signature(p)));
                used.extend(facts.selected_polymorphs.of(Owner::Body(p)));
                used.extend(facts.tried_instances.of(Owner::Body(p)));
                used.extend(facts.needed_bodies.of(Owner::Body(p)));
                facts.polymorph_summaries = None;
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
                gone.push(p);
            }
        }

        self.pr.body_queue.retain(|id| !gone.contains(id));
    }

    /// Whether an edit took `id` away: the compile keeps it in its tables.
    pub(in crate::ide) fn ide_gone(&self, id: ProcId) -> bool {
        self.ed
            .facts()
            .is_some_and(|facts| facts.gone.contains(&id))
    }

    /// The struct the declaration in `state` stands for, if any.
    fn ide_struct_resolved(&self, state: &EntityState) -> Option<StructId> {
        match state {
            EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) => match *self.ty.types.kind(*t) {
                TypeKind::Struct(s) => Some(s),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a declaration other than `id`, still in its scope, resolves to what `same`
    /// accepts.
    fn ide_held_beside(&self, id: EntityId, same: impl Fn(&Resolved) -> bool) -> bool {
        (0..self.ns.entities.len() as u32)
            .map(EntityId)
            .filter(|&other| other != id)
            .any(|other| {
                let e = self.entity(other);

                matches!(&e.state, EntityState::Done(r) if same(r))
                    && self
                        .scope_all_names(e.scope)
                        .get(&e.name)
                        .is_some_and(|ids| ids.contains(&other))
            })
    }

    /// Takes back what the editor recorded for a declaration that is going: its resolution,
    /// and the body and signature of the procedure it made.
    pub(super) fn ide_forget_entity(
        &mut self,
        id: EntityId,
        errors: &mut Vec<Diagnostic>,
        used: &mut Vec<ProcId>,
    ) {
        // A procedure or struct another declaration holds too stays: this one only names it
        // (`B :: A;`, `op :: #procedure_of_call f(x)`, `T :: type_of(x.member)`). One written
        // in the text that goes is taken back with that text (`ide_forget_procs_within`).
        let made = match &self.entity(id).state {
            EntityState::Done(Resolved::Proc(p)) => Some(*p).filter(|p| {
                !self.ide_held_beside(id, |r| matches!(r, Resolved::Proc(o) if o == p))
            }),
            _ => None,
        };
        // A struct it made had its members laid out under an owner of their own.
        let laid_out = self
            .ide_struct_resolved(&self.entity(id).state)
            .filter(|&s| {
                !self.ide_held_beside(id, |r| {
                    matches!(r, Resolved::Const { value: Value::Type(t), .. }
                    if matches!(*self.ty.types.kind(*t), TypeKind::Struct(o) if o == s))
                })
            });

        // An instance is not the declaration's either: other callers share it, and the one made
        // again here names it again without checking it. It goes if nothing uses it after the
        // edit (`ide_drop_unused`).
        let made = made.filter(|&p| {
            let instance = self.proc(p).generic.is_some() && self.proc(p).bindings.is_some();

            if instance {
                used.push(p);
            }

            !instance
        });
        let instances = self.ide_forget_instances_made_for(id);

        if let Some(facts) = self.ed.facts_mut() {
            errors.extend(facts.errors_of(Owner::Entity(id)));
            facts.retract(Owner::Entity(id));

            for s in instances {
                errors.extend(facts.errors_of(Owner::Layout(s)));
                facts.retract(Owner::Layout(s));
            }

            if let Some(s) = laid_out {
                errors.extend(facts.errors_of(Owner::Layout(s)));
                facts.retract(Owner::Layout(s));
            }

            if let Some(p) = made {
                errors.extend(facts.errors_of(Owner::Body(p)));
                errors.extend(facts.errors_of(Owner::Signature(p)));
                used.extend(facts.selected_polymorphs.of(Owner::Body(p)));
                used.extend(facts.tried_instances.of(Owner::Body(p)));
                used.extend(facts.needed_bodies.of(Owner::Body(p)));
                // The summaries of the polymorphic procedures were kept as they stood; one that
                // goes is made again from the live compile when they are asked for.
                facts.polymorph_summaries = None;
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
            }
        }

        if let Some(p) = made {
            self.pr.body_queue.retain(|&queued| queued != p);
        }
    }
}
