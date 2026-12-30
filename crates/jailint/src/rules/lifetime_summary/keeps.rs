//! Values a body keeps where its caller can still reach them once it returns.
//!
//! `open :: (o: *Owner) -> *Item { item := New(Item); array_add(*o.items, item); return item; }`
//! keeps `item` in storage reached through `o`, so the caller does not own the result: `o.items`
//! does. A holder is a parameter, through which the storage is reached, or `None` for a global.
use super::{
    Def, Event, HashSet, LifetimeArgument, Path, Procs, Resolver, Root, Val, returning_blocks,
    value,
};
use crate::rules::lifetime_summary::Seen;

/// What [`Resolver::infer_keeps`] finds: see `Summary::keeps` and `Summary::kept_returns`.
pub(super) struct Keeps {
    pub formals: HashSet<(usize, Option<usize>)>,
    pub returns: HashSet<(usize, Option<usize>)>,
}

impl Resolver<'_> {
    pub(super) fn infer_keeps(&mut self, all: &Procs) -> Keeps {
        let body = self.body;
        let live = returning_blocks(body, all, self.targets);
        let mut formals = HashSet::default();
        // Values kept for the caller, each with its holder.
        let mut kept: Vec<(Val, Option<usize>)> = Vec::new();
        let mut returned = Vec::new();

        for event in body
            .blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| live.contains(*i))
            .flat_map(|(_, b)| &b.events)
        {
            match event {
                Event::Store {
                    place,
                    value,
                    ty,
                    ..
                } if self.compiler.ty.types.is_pointer(*ty)
                    || self.compiler.ir_ty(*ty).is_none() =>
                {
                    let p = self.places.place(*place, *ty);
                    let target = self.location(p, all, &mut Seen::default(), 0);
                    let Some(holder) = target.as_ref().and_then(|t| self.holder(t)) else {
                        continue;
                    };

                    if let Some(Path {
                        root: Root::Parameter(formal),
                        steps,
                    }) = self.value(*value, all)
                        && steps.is_empty()
                        && holder != Some(formal)
                    {
                        formals.insert((formal, holder));
                    }

                    kept.push((*value, holder));
                }
                Event::Call {
                    args,
                    results,
                    expands: false,
                    ..
                }
                | Event::IndirectCall {
                    args,
                    results,
                    allocator: false,
                    ..
                } => {
                    for callee in self.call_targets(event).procedures {
                        let Some(called) = all.get(&callee) else {
                            continue;
                        };

                        for &(formal, holder) in &called.keeps {
                            let Some(holder) = self.argument_holder(holder, args, all) else {
                                continue;
                            };
                            let Some(arg) = args.iter().find(|a| a.formal == formal) else {
                                continue;
                            };

                            if let Some(Path {
                                root: Root::Parameter(formal),
                                steps,
                            }) = self.argument_trace(arg, all, &mut Seen::default(), 0)
                                && steps.is_empty()
                                && holder != Some(formal)
                            {
                                formals.insert((formal, holder));
                            }

                            kept.extend(value(arg).map(|v| (v, holder)));
                        }

                        for &(index, holder) in &called.kept_returns {
                            let Some(holder) = self.argument_holder(holder, args, all) else {
                                continue;
                            };

                            kept.extend(
                                results
                                    .iter()
                                    .filter(|(i, ..)| *i == index)
                                    .map(|(_, v, _)| (*v, holder)),
                            );
                        }
                    }
                }
                Event::Return {
                    value,
                    index,
                    ..
                } => returned.push((*index, *value)),
                _ => {}
            }
        }

        let kept: Vec<_> = kept
            .into_iter()
            .filter_map(|(v, holder)| {
                Some((self.allocation(v, all, &mut HashSet::default())?, holder))
            })
            .collect();
        let returns = returned
            .into_iter()
            .filter_map(|(index, v)| {
                Some((index, self.allocation(v, all, &mut HashSet::default())?))
            })
            .flat_map(|(index, allocation)| {
                kept.iter()
                    .filter(move |(v, _)| *v == allocation)
                    .map(move |(_, holder)| (index, *holder))
            })
            .collect();

        Keeps {
            formals,
            returns,
        }
    }

    /// Who holds storage at `target` for the caller: `Some(Some(n))` for storage reached through
    /// parameter `n`, `Some(None)` for a global, `None` for storage the body owns.
    fn holder(&self, target: &Path) -> Option<Option<usize>> {
        match target.root {
            Root::Parameter(formal) => Some(Some(formal)),
            Root::ScopedGlobal(..) => Some(None),
            Root::Local(place) => {
                let root = self.places.paths[self.places.root_of(place)].0.0;

                self.body
                    .globals
                    .iter()
                    .any(|(v, _)| *v == root)
                    .then_some(None)
            }
            _ => None,
        }
    }

    /// A callee's holder in this body's terms: a global stays one, and a parameter of the
    /// callee becomes the holder of what this call passes it.
    fn argument_holder(
        &self,
        holder: Option<usize>,
        args: &[LifetimeArgument],
        all: &Procs,
    ) -> Option<Option<usize>> {
        let Some(formal) = holder else {
            return Some(None);
        };
        let arg = args.iter().find(|a| a.formal == formal)?;

        self.holder(&self.argument_trace(arg, all, &mut Seen::default(), 0)?)
    }

    /// The call result `v` holds, followed through copies and the locals it was stored in.
    fn allocation(&self, v: Val, all: &Procs, visiting: &mut HashSet<Val>) -> Option<Val> {
        if !visiting.insert(v) {
            return None;
        }

        let [def] = self.values.get(&v)?.as_slice() else {
            return None;
        };

        match def {
            Def::Call(..) | Def::Indirect(..) | Def::Resize(..) => Some(v),
            Def::Copy(source) => self.allocation(*source, all, visiting),
            Def::Load(p, _) if !self.params.contains_key(p) => {
                let source = if let Some(source) = self.load_sources.get(&v) {
                    *source
                } else if let Some(source) = self.stored_load(v, all) {
                    source
                } else if self.places.paths[*p].1.is_empty()
                    && let Some([source]) = self.writes.get(p).map(Vec::as_slice)
                {
                    *source
                } else {
                    return None;
                };

                self.allocation(source, all, visiting)
            }
            _ => None,
        }
    }
}
