//! Conservative write and retention effects, solved after return provenance.
use super::{
    Effect, Event, HashSet, Kind, LifetimeArgument, Path, Procs, Resolver, Root, Step, Summary,
    chain, flow::on_every_path, insert, returning_blocks, value,
};
use crate::rules::lifetime_summary::Seen;

impl Resolver<'_> {
    fn argument_dependencies(
        &self,
        formals: &HashSet<usize>,
        args: &[LifetimeArgument],
        all: &Procs,
    ) -> HashSet<usize> {
        let mut out = HashSet::default();

        for formal in formals {
            let Some(arg) = args.iter().find(|a| a.formal == *formal) else {
                continue;
            };

            match self.argument_trace(arg, all, &mut Seen::default(), 0) {
                Some(Path {
                    root: Root::Parameter(formal),
                    ..
                }) => {
                    out.insert(formal);
                }
                None => {
                    if let Some(value) = value(arg) {
                        out.extend(self.potential(value));
                    }
                }
                _ => {}
            }
        }

        out
    }

    pub(super) fn infer_writes(&mut self, mut next: Summary, all: &Procs) -> Summary {
        let body = self.body;
        let mut writes = Vec::new();
        let mut unknown_write = HashSet::default();
        let mut escapes = HashSet::default();
        let live = returning_blocks(body, all, self.targets);
        // The paths each block writes for certain.
        let mut written = vec![Vec::new(); body.blocks.len()];
        // What each block writes and frees of its parameters, in the order it does it. One event's
        // own writes come before its frees: a call's effects carry no order of their own, and
        // freeing last never claims a free that precedes the write.
        let mut ordered: Vec<Vec<super::order::Item>> = vec![Vec::new(); body.blocks.len()];

        for (at, event) in body
            .blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| live.contains(*i))
            .flat_map(|(i, b)| b.events.iter().map(move |e| (i, e)))
        {
            let before = writes.len();

            self.write_event(event, all, &mut writes, &mut unknown_write, &mut escapes);
            let new_writes: Vec<&Effect> = writes[before..].iter().map(|(e, _)| e).collect();

            written[at].extend(
                (new_writes.iter())
                    .filter(|e| e.kind == Kind::Write && e.guard.is_none() && e.exported())
                    .map(|e| e.target.clone()),
            );
            let frees = if matches!(
                event,
                Event::Call {
                    expands: false,
                    ..
                } | Event::IndirectCall {
                    allocator: false,
                    ..
                }
            ) {
                self.call_effects(event, all, true)
            } else {
                Vec::new()
            };
            let frees: Vec<&Effect> = frees
                .iter()
                .map(|(e, _)| e)
                .filter(|e| e.kind == Kind::Free)
                .collect();
            let pairs = match event {
                Event::Call {
                    callee,
                    expands: false,
                    ..
                } => all.get(callee).map(|s| &s.free_then_write),
                _ => None,
            };

            ordered[at].extend(super::order::call_items(&new_writes, &frees, pairs));
        }

        let overwrites = (on_every_path(body, &written).into_iter())
            .cloned()
            .collect();
        let retains = self.infer_retains(all, &live, &writes, &unknown_write);
        let free_then_write = if writes
            .iter()
            .any(|(e, _)| e.kind == Kind::Write && e.exported())
        {
            super::order::frees_before_writes(body, &live, &ordered)
        } else {
            HashSet::default()
        };

        let keeps = self.infer_keeps(all);

        next.unknown_write.extend(unknown_write);
        next.escapes.extend(escapes);
        next.keeps.extend(keeps.formals);
        next.kept_returns.extend(keeps.returns);
        next.retains = retains;
        next.overwrites = overwrites;
        next.free_then_write = free_then_write;

        for (effect, witness) in writes {
            insert(&mut next.may, effect, witness);
        }

        // A write nobody can place may be any of them.
        let unknown = &next.unknown_write;

        next.may.retain(|effect, _| {
            effect.kind != Kind::Write
                || !matches!(effect.target.root, Root::Parameter(p) if unknown.contains(&p))
        });
        next
    }

    /// Whether `target` is the data pointer of an array that a `@GrowsArray` procedure, or a
    /// helper of one, re-points at new storage: that move is the growth the note already states,
    /// not a separate overwrite of what the pointer used to hold.
    fn moves_grown_storage(&self, target: &Path) -> bool {
        let [.., Step::Field(field)] = target.steps.as_slice() else {
            return false;
        };

        field.as_str() == "data"
            && self
                .compiler
                .proc_has_note(self.body.procedure, "GrowsArray")
    }

    fn write_event(
        &mut self,
        event: &Event,
        all: &Procs,
        writes: &mut Vec<(Effect, Vec<super::Site>)>,
        unknown_write: &mut HashSet<usize>,
        escapes: &mut HashSet<usize>,
    ) {
        {
            match event {
                Event::Initialize {
                    place,
                    ty,
                    span,
                } => {
                    let p = self.places.place(*place, *ty);

                    if let Some(target) = self.location(p, all, &mut Seen::default(), 0)
                        && matches!(target.root, Root::Parameter(_))
                    {
                        writes.push((
                            Effect {
                                target,
                                kind: Kind::Write,
                                guard: None,
                            },
                            vec![self.site(*span)],
                        ));
                    } else if self.places.unresolved(p) {
                        unknown_write.extend(self.potential(self.places.paths[p].0.0));
                    }
                }
                Event::Store {
                    place,
                    value,
                    ty,
                    span,
                    ..
                } if self.compiler.ty.types.is_pointer(*ty)
                    || self.compiler.ir_ty(*ty).is_none() =>
                {
                    let p = self.places.place(*place, *ty);
                    let resolved = self.location(p, all, &mut Seen::default(), 0);

                    if self.places.unresolved(p)
                        && resolved
                            .as_ref()
                            .is_none_or(|p| !matches!(p.root, Root::Parameter(_)))
                    {
                        unknown_write.extend(self.potential(self.places.paths[p].0.0));
                    }

                    let owned =
                        !self.places.unresolved(p) && self.owned.contains(&self.places.root_of(p));

                    if let Some(Path {
                        root: Root::Parameter(formal),
                        ..
                    }) = self.value(*value, all)
                        && !owned
                        && resolved.as_ref().is_none_or(|target| match target.root {
                            Root::Local(root) => !self.owned.contains(&root),
                            Root::Parameter(_)
                            | Root::ScopedGlobal(..)
                            | Root::CallerAllocator
                            | Root::AllocatorParameter(_)
                            | Root::AllocatorDefault(_)
                            | Root::Heap
                            | Root::Temporary
                            | Root::Watermark
                            | Root::Until(_) => true,
                        })
                    {
                        let restored = resolved.as_ref().and_then(|target| {
                            if self.compiler.ty.types.is_pointer(*ty) {
                                target.clone().append(&[Step::Deref])
                            } else {
                                Some(target.clone())
                            }
                        });

                        if self.value(*value, all) != restored {
                            escapes.insert(formal);
                        }
                    }

                    if let Some(target) = resolved
                        && matches!(target.root, Root::Parameter(_))
                    {
                        let expected = if self.compiler.ty.types.is_pointer(*ty) {
                            target.clone().append(&[Step::Deref])
                        } else {
                            Some(target.clone())
                        };

                        if self.value(*value, all) != expected && !self.moves_grown_storage(&target)
                        {
                            writes.push((
                                Effect {
                                    target,
                                    kind: Kind::Write,
                                    guard: None,
                                },
                                vec![self.site(*span)],
                            ));
                        }
                    }
                }
                Event::Call {
                    args,
                    span,
                    expands: false,
                    ..
                }
                | Event::IndirectCall {
                    args,
                    span,
                    allocator: false,
                    ..
                } => {
                    for callee in self.call_targets(event).procedures {
                        if let Some(called) = all.get(&callee) {
                            let query = super::reads::address_query(self.compiler, callee, args);
                            let queried;
                            let accessed = if query {
                                queried = called
                                    .unknown_write
                                    .iter()
                                    .copied()
                                    .filter(|n| *n != 3)
                                    .collect();
                                &queried
                            } else {
                                &called.unknown_write
                            };

                            unknown_write.extend(self.argument_dependencies(accessed, args, all));
                            escapes.extend(self.argument_dependencies(&called.escapes, args, all));
                        }
                    }

                    for (effect, witness) in self.call_effects(event, all, false) {
                        if effect.kind == Kind::Write && effect.exported() {
                            writes.push((effect, chain(self.site(*span), &witness)));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
