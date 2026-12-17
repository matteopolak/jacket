//! Conservative write and retention effects, solved after return provenance.
use super::{
    Effect, Event, HashMap, HashSet, Kind, LifetimeArgument, Path, ProcId, Procs, Resolver, Root,
    Step, Writes, chain, returning_blocks, value,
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

    pub(super) fn infer_writes(&mut self, all: &Procs) -> Writes {
        let body = self.body;
        let mut writes = Vec::new();
        let mut unknown_write = HashSet::default();
        let mut escapes = HashSet::default();
        let live = returning_blocks(body, all, self.targets);
        let mut block_writes: Vec<Vec<(Effect, Vec<super::Site>)>> =
            vec![Vec::new(); body.blocks.len()];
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
            block_writes[at].extend(writes[before..].iter().cloned());
            let new_writes: Vec<&Effect> = writes[before..].iter().map(|(e, _)| e).collect();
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

        let located = super::flow::BlockEffects::new(&block_writes);
        let overwrites = writes
            .iter()
            .map(|(effect, _)| effect)
            .filter(|effect| effect.kind == Kind::Write && effect.exported())
            .filter(|effect| super::flow::guaranteed(body, &located, effect).is_some())
            .map(|effect| effect.target.clone())
            .collect();
        let retains = self.infer_retains(all, &writes, &unknown_write);
        let free_then_write = if writes
            .iter()
            .any(|(e, _)| e.kind == Kind::Write && e.exported())
        {
            super::order::frees_before_writes(body, &live, &ordered)
        } else {
            HashSet::default()
        };

        Writes {
            effects: writes,
            unknown: unknown_write,
            escapes,
            keeps: self.infer_keeps(all),
            retains,
            overwrites,
            free_then_write,
        }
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
                        if let Some(called) = all.get(callee) {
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

impl super::Summaries {
    pub(super) fn propagate_writes<'a>(
        &mut self,
        cache: &mut super::prepared::Cache<'a>,
        compiler: &'a super::Compiler,
        valid: &HashMap<ProcId, &'a super::LifetimeBody>,
        components: &[Vec<ProcId>],
        graph: &HashMap<ProcId, Vec<ProcId>>,
        wanted: super::Wanted<'_>,
    ) {
        // Returns are stable. Solve callees before callers, iterating only recursive SCCs.
        for component in components.iter().filter(|c| wanted(c)) {
            if jaic::interrupt::should_stop() {
                return;
            }

            let recursive = component.len() > 1 || graph[&component[0]].contains(&component[0]);
            let mut resolvers = HashMap::default();

            loop {
                let mut changed = false;

                for id in component {
                    if jaic::interrupt::should_stop() {
                        return;
                    }

                    let resolver = resolvers.entry(*id).or_insert_with(|| {
                        Resolver::cached(
                            cache,
                            compiler,
                            *id,
                            valid[id],
                            &self.procs,
                            &self.targets,
                            &self.allocators,
                        )
                    });
                    let Writes {
                        effects: writes,
                        unknown: unknown_write,
                        escapes,
                        keeps,
                        retains,
                        overwrites,
                        free_then_write,
                    } = resolver.infer_writes(&self.procs);
                    let summary = std::sync::Arc::make_mut(self.procs.get_mut(id).unwrap());
                    let count = |s: &super::Summary| {
                        s.unknown_write.len()
                            + s.escapes.len()
                            + s.keeps.len()
                            + s.kept_returns.len()
                    };
                    let previous = count(summary);

                    summary.unknown_write.extend(unknown_write);
                    summary.escapes.extend(escapes);
                    summary.keeps.extend(keeps.formals);
                    summary.kept_returns.extend(keeps.returns);
                    changed |= previous != count(summary);
                    let before = summary.may.len();

                    summary.may.retain(|e, _| !matches!(e.target.root, Root::Parameter(p) if e.kind == Kind::Write && summary.unknown_write.contains(&p)));
                    changed |= before != summary.may.len();
                    changed |= summary.retains != retains;
                    summary.retains = retains;
                    changed |= summary.overwrites != overwrites;
                    summary.overwrites = overwrites;
                    changed |= summary.free_then_write != free_then_write;
                    summary.free_then_write = free_then_write;

                    for (effect, witness) in writes {
                        if matches!(effect.target.root, Root::Parameter(p) if effect.kind == Kind::Write && summary.unknown_write.contains(&p))
                        {
                            continue;
                        }

                        changed |= super::insert(&mut summary.may, effect, witness);
                    }
                }

                if !changed || !recursive {
                    break;
                }
            }
        }
    }
}
