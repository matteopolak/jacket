//! Storage provenance of checked values and selected allocation results.
use super::{
    ArrayKind, Def, Event, Guard, Kind, Path, Procs, Projection, Resolver, Root, Step, TypeKind,
    Val, value,
};
use crate::rules::lifetime_summary::Seen;

impl Resolver<'_> {
    /// Where `v` certainly comes from, whatever any argument is.
    pub(super) fn trace(
        &self,
        v: Val,
        summaries: &Procs,
        visiting: &mut Seen,
        depth: usize,
    ) -> Option<Path> {
        self.guarded_trace(v, summaries, visiting, depth)
            .and_then(|(path, guard)| guard.is_none().then_some(path))
    }

    /// Where `v` certainly comes from when a parameter has the value of the guard.
    pub(super) fn guarded_trace(
        &self,
        v: Val,
        summaries: &Procs,
        visiting: &mut Seen,
        depth: usize,
    ) -> Option<(Path, Guard)> {
        if depth > 24 || !visiting.insert(v) {
            return None;
        }

        if let Some(cast) = self.address_casts.get(&v).filter(|c| c.to_pointer) {
            let original = self.integer_address_source(
                cast.source,
                summaries,
                &mut Seen::default(),
                depth + 1,
            )?;
            let origin = self.guarded_trace(original, summaries, visiting, depth + 1);

            visiting.remove(v);

            return origin;
        }

        let defs = self.values.get(&v)?;
        let mut result = None;
        let derived = defs.iter().any(|d| matches!(d, Def::Borrow(_)));

        for def in defs {
            if derived && !matches!(def, Def::Borrow(_)) {
                continue;
            }

            let mut guard = None;
            // An origin that depends on a parameter hands its condition on.
            let mut follow = |source, visiting: &mut Seen| {
                let (path, condition) =
                    self.guarded_trace(source, summaries, visiting, depth + 1)?;

                guard = condition;
                Some(path)
            };
            let path = match def {
                Def::Parameter(formal) => Path::from(Root::Parameter(*formal)),
                Def::Address(p) => {
                    let ty = self.places.types.get(p).copied().or_else(|| {
                        self.places.paths[*p]
                            .1
                            .is_empty()
                            .then_some(self.places.paths[*p].0.1)
                    });
                    let descriptor = ty.is_some_and(|ty| {
                        matches!(
                            self.compiler.ty.types.kind(ty),
                            TypeKind::String
                                | TypeKind::Array {
                                    kind: ArrayKind::View,
                                    ..
                                }
                        )
                    });

                    if self.return_mode.get()
                        && descriptor
                        && self.places.paths[*p].1.is_empty()
                        && !self.params.contains_key(p)
                    {
                        self.field_origin(
                            v,
                            ty?,
                            &[Projection::Field(jaic::intern::Sym::intern("data"))],
                            summaries,
                            depth + 1,
                        )
                        .or_else(|| self.location(*p, summaries, visiting, depth + 1))?
                    } else {
                        self.location(*p, summaries, visiting, depth + 1)?
                    }
                }
                Def::Borrow(p) => self
                    .location(*p, summaries, visiting, depth + 1)?
                    .append(&[Step::Storage])?,
                Def::Copy(v) => follow(*v, visiting)?,
                Def::Load(p, ty) => {
                    if let Some((formal, _)) = self.params.get(p) {
                        if self.exposed.contains(p)
                            || self.writes.get(p).is_none_or(|w| w.len() != 1)
                        {
                            return None;
                        }

                        Path::from(Root::Parameter(*formal))
                    } else if !self.compiler.ty.types.is_pointer(*ty) {
                        let path = self.location(*p, summaries, visiting, depth + 1)?;

                        if matches!(path.root, Root::Parameter(_)) && path.steps.is_empty() {
                            path.append(&[Step::Deref])?
                        } else {
                            path
                        }
                    } else if self.owned.contains(&self.places.root_of(*p))
                        && !self.places.paths[*p].1.is_empty()
                        && !self.places.unresolved(*p)
                        && !self.exposed.contains(&self.places.root_of(*p))
                        && self.write_sources.contains_key(p)
                    {
                        let source = self.load_sources.get(&v)?;
                        follow(*source, visiting)?
                    } else if let Some(source) = self.stored_load(v, summaries) {
                        follow(source, visiting)?
                    } else if self.rewritten_local_field(*p, summaries) {
                        // What was loaded may be any of the values stored there, not what the
                        // field holds now.
                        return None;
                    } else if !self.places.paths[*p].1.is_empty() {
                        self.location(*p, summaries, visiting, depth + 1)?
                            .append(&[Step::Deref])?
                    } else if let Some(writes) = self.writes.get(p) {
                        let [v] = writes.as_slice() else {
                            return None;
                        };
                        follow(*v, visiting)?
                    } else {
                        let path = self.location(*p, summaries, visiting, depth + 1)?;

                        if self.compiler.ty.types.is_pointer(*ty) {
                            path.append(&[Step::Deref])?
                        } else {
                            path
                        }
                    }
                }
                Def::Call(callee, args, i) => {
                    let summary = summaries.get(callee)?;
                    let (path, condition) = if self.allocation_mode.get() {
                        summary
                            .allocations
                            .get(i)
                            .or_else(|| summary.returns.get(i))?
                    } else {
                        summary
                            .allocations
                            .get(i)
                            .filter(|(_, g)| {
                                g.is_some_and(|(f, c)| {
                                    args.iter().any(|a| a.formal == f && a.constant == Some(c))
                                })
                            })
                            .or_else(|| summary.returns.get(i))?
                    };

                    if let Some((formal, expected)) = condition {
                        let mode = args.iter().find(|a| a.formal == *formal)?;

                        guard = self.mode_guard(mode, *expected, summaries)?;
                    }

                    let mut path = path.clone();

                    path.root = self.allocation_root(&path.root, v, args)?;
                    self.substitute(&path, args, summaries, visiting, depth + 1)?
                }
                Def::Indirect(callee, args, index) => {
                    self.indirect_return(*callee, args, *index, summaries, visiting, depth + 1)?
                }
                Def::Resize(callee, args) => {
                    let mode = args.first()?;

                    if mode.constant == Some(0)
                        || self.allocation_mode.get() && mode.constant.is_none()
                    {
                        guard = self.mode_guard(mode, 0, summaries)?;

                        if let Some(root) = self.context.indirect.get(callee).and_then(|s| s.root())
                        {
                            Path::from(root)
                        } else {
                            self.indirect_return(*callee, args, 0, summaries, visiting, depth + 1)
                                .unwrap_or(Path::from(Root::Heap))
                        }
                    } else {
                        let resized = self.mode_guard(mode, 1, summaries)?;
                        let path = follow(value(args.get(3)?)?, visiting)?;

                        guard = guard.or(resized);
                        path
                    }
                }
            };

            let origin = Some((path, guard));

            if result.is_some() && result != origin {
                return None;
            }

            result = origin;
        }

        visiting.remove(v);
        result
    }
}

impl Resolver<'_> {
    /// A field or element of a local that is stored into more than once, by this body or by a
    /// procedure it hands the local's address to.
    fn rewritten_local_field(&self, place: usize, summaries: &Procs) -> bool {
        if !self.owned.contains(&self.places.root_of(place))
            || self.places.paths[place].1.is_empty()
        {
            return false;
        }

        self.writes.get(&place).is_some_and(|w| w.len() > 1)
            || self.writes.contains_key(&place) && self.rewritten_by_call(place, summaries)
    }

    fn rewritten_by_call(&self, place: usize, summaries: &Procs) -> bool {
        let events = self.body.blocks.iter().flat_map(|b| &b.events);

        events.into_iter().any(|event| {
            let Event::Call {
                callee,
                args,
                ..
            } = event
            else {
                return false;
            };
            let Some(summary) = summaries.get(callee) else {
                return false;
            };

            args.iter().any(|arg| {
                let Some(defs) = value(arg).and_then(|v| self.values.get(&v)) else {
                    return false;
                };

                defs.iter().any(|def| {
                    let Def::Address(holder) = *def else {
                        return false;
                    };

                    if !self.places.contains(holder, place) {
                        return false;
                    }

                    let below = &self.places.paths[place].1[self.places.paths[holder].1.len()..];
                    let written: Option<Vec<_>> = below
                        .iter()
                        .map(|p| match p {
                            Projection::Field(name) => Some(Step::Field(*name)),
                            Projection::Element(i) => Some(Step::Element(*i)),
                            _ => None,
                        })
                        .collect();

                    written.is_some_and(|written| {
                        summary.may.keys().any(|e| {
                            e.kind == Kind::Write
                                && e.target.root == Root::Parameter(arg.formal)
                                && written.starts_with(&e.target.steps)
                        })
                    })
                })
            })
        })
    }

    /// The value a load of caller-owned memory yields because this body stored it there, found on
    /// first use so the calls in between can be judged by the summaries solved by then.
    pub(super) fn stored_load(&self, load: Val, summaries: &Procs) -> Option<Val> {
        self.core
            .stored_loads
            .get_or_init(|| {
                super::return_fields::stored_loads(
                    self.body,
                    &self.places,
                    &self.write_sources,
                    &self.owned,
                    summaries,
                )
            })
            .get(&load)
            .copied()
    }
}
