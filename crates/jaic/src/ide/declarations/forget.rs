//! What goes with a declaration that an edit takes away: the entities it made, the procedures
//! written in its text, and what the editor recorded for them.
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::ide::Owner;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Value};
use crate::source::{FileId, Span};
use crate::types::TypeKind;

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

    /// Takes back what the editor recorded for a declaration that is going: its resolution,
    /// and the body and signature of the procedure it made.
    pub(super) fn ide_forget_entity(
        &mut self,
        id: EntityId,
        errors: &mut Vec<Diagnostic>,
        used: &mut Vec<ProcId>,
    ) {
        // What an alias (`B :: A;`) resolves to is another declaration's, which stays.
        let alias = matches!(
            &self.entity(id).kind,
            EntityKind::Decl { decl, .. } if matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Ident(_) | ast::ExprKind::Member(..))
            )
        );
        let made = match &self.entity(id).state {
            EntityState::Done(Resolved::Proc(p)) if !alias => Some(*p),
            _ => None,
        };
        // A struct it made had its members laid out under an owner of their own.
        let laid_out = match &self.entity(id).state {
            EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) if !alias => match *self.ty.types.kind(*t) {
                TypeKind::Struct(s) => Some(s),
                _ => None,
            },
            _ => None,
        };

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
