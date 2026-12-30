//! What a procedure reads through its parameters: which it always reads, and the paths it
//! reads, which say what an asynchronous callback captures and which members a call needs.
use jaic::ide::lifetimes::LifetimeOperand;
use jaic::intern::Sym;

use super::{
    Event, HashMap, HashSet, LifetimeArgument, Path, Procs, Resolver, Root, Step, Summary,
    flow::on_every_path, value,
};
use crate::rules::lifetime_summary::Seen;

mod protocol;
pub(in crate::rules) use protocol::address_query;

/// The storage read through each parameter, as paths from what the parameter points at.
pub(in crate::rules) type Reads = HashMap<usize, HashSet<Vec<Step>>>;

/// The pointers a path of a read goes through. A read further on is one of the last of them, so
/// that a recursive structure has few paths.
const MAX_POINTERS: usize = 2;

/// `steps`, cut after the last pointer that is kept.
fn cut(mut steps: Vec<Step>) -> Vec<Step> {
    let last = (steps.iter().enumerate())
        .filter(|(_, step)| !matches!(step, Step::Field(_)))
        .nth(MAX_POINTERS - 1);

    if let Some((i, _)) = last {
        steps.truncate(i + 1);
    }

    steps
}

/// The members `path` goes through before any pointer.
pub(in crate::rules) fn members(path: &[Step]) -> Vec<Sym> {
    path.iter()
        .map_while(|step| match step {
            Step::Field(name) => Some(*name),
            _ => None,
        })
        .collect()
}

impl Resolver<'_> {
    pub(super) fn infer_reads(&mut self, mut next: Summary, all: &Procs) -> Summary {
        // What each block certainly reads: by each path, at the paths before it too, so that two
        // branches that read other members have both read the parameter.
        let mut certain = vec![Vec::new(); self.body.blocks.len()];
        let add = |reads: &mut Vec<_>, formal, path: &[Step]| {
            reads.extend((0..=path.len()).map(|n| (formal, path[..n].to_vec())));
        };

        for (block, reads) in self.body.blocks.iter().zip(&mut certain) {
            for event in &block.events {
                if let Some((formal, path)) = self.own_read(event, all) {
                    add(reads, formal, &path);
                    next.may_reads.entry(formal).or_default().insert(path);
                }

                let sure = self.read_arguments(event, all, true);

                for arg in self.read_arguments(event, all, false) {
                    let Some(base) = self.argument_trace(arg, all, &mut Seen::default(), 0) else {
                        continue;
                    };
                    let Root::Parameter(formal) = base.root else {
                        continue;
                    };

                    next.may_reads
                        .entry(formal)
                        .or_default()
                        .extend(self.read_through(event, arg, &base, all, false));

                    if sure.iter().any(|a| std::ptr::eq(*a, arg)) {
                        for path in self.read_through(event, arg, &base, all, true) {
                            add(reads, formal, &path);
                        }
                    }
                }
            }
        }

        for (formal, path) in on_every_path(self.body, &certain) {
            next.reads.entry(*formal).or_default().insert(path.clone());
        }

        next.address_queries = self.address_queries(&next, all);
        next
    }

    /// The read an event of this body makes through a parameter.
    fn own_read(&self, event: &Event, all: &Procs) -> Option<(usize, Vec<Step>)> {
        let (path, member) = match *event {
            Event::ReadMemory {
                value, ..
            } => (self.value(value, all)?, None),
            Event::Field {
                base,
                base_ty,
                indirect: true,
                name,
                ..
            } => {
                let path = match base {
                    LifetimeOperand::Value(value) => self.value(value, all)?,
                    LifetimeOperand::Place(place) => {
                        let p = self.places.existing(place, base_ty)?;

                        if let Some(&(formal, _)) = self.params.get(&p) {
                            Path {
                                root: Root::Parameter(formal),
                                steps: Vec::new(),
                            }
                        } else {
                            let [value] = self.writes.get(&p)?.as_slice() else {
                                return None;
                            };

                            self.value(*value, all)?
                        }
                    }
                    LifetimeOperand::Other => return None,
                };

                (path, Some(Step::Field(name)))
            }
            _ => return None,
        };
        let Root::Parameter(formal) = path.root else {
            return None;
        };

        Some((formal, cut(path.steps.into_iter().chain(member).collect())))
    }

    /// The storage a call reads through `arg`, which points at `base`.
    fn read_through(
        &self,
        event: &Event,
        arg: &LifetimeArgument,
        base: &Path,
        all: &Procs,
        must: bool,
    ) -> Vec<Vec<Step>> {
        self.read_paths(event, arg, all, must)
            .into_iter()
            .map(|steps| {
                let held = Path {
                    root: Root::Parameter(arg.formal),
                    steps,
                };
                let inner = self.argument_steps(&held, arg).unwrap_or_default();

                cut(base.steps.iter().copied().chain(inner).collect())
            })
            .collect()
    }

    /// The paths a call reads through `arg`: those of every target when `must`, else of any. The
    /// empty path reads the whole pointee, or something in it. A target of the same component
    /// has only the reads found so far: the component is solved until there are no more.
    fn read_paths(
        &self,
        event: &Event,
        arg: &LifetimeArgument,
        all: &Procs,
        must: bool,
    ) -> HashSet<Vec<Step>> {
        let whole = || HashSet::from_iter([Vec::new()]);
        let targets = self.call_targets(event);

        if targets.unknown {
            return whole();
        }

        let of = |proc: &super::ProcId| match all.get(proc) {
            Some(s) if s.memory.is_none() && self.compiler.proc(*proc).lit.has_body() => {
                let reads = if must {
                    &s.reads
                } else {
                    &s.may_reads
                };

                reads.get(&arg.formal).cloned().unwrap_or_default()
            }
            _ => whole(),
        };

        targets
            .procedures
            .iter()
            .map(of)
            .reduce(|mut paths, other| {
                if must {
                    paths.retain(|p| other.contains(p));
                } else {
                    paths.extend(other);
                }

                paths
            })
            .unwrap_or_else(whole)
    }

    /// The member chains a call may read through `arg`; `None` when any target is unknown or
    /// reads the whole pointee.
    pub(in crate::rules) fn read_members(
        &self,
        event: &Event,
        arg: &LifetimeArgument,
        all: &Procs,
    ) -> Option<Vec<Vec<Sym>>> {
        let chains: Vec<_> = (self.read_paths(event, arg, all, false).iter())
            .map(|path| members(path))
            .collect();

        (!chains.iter().any(Vec::is_empty)).then_some(chains)
    }

    /// The pointer arguments a call reads through: that every target does when `guaranteed`, else
    /// that any may.
    pub(in crate::rules) fn read_arguments<'e>(
        &self,
        event: &'e Event,
        all: &Procs,
        guaranteed: bool,
    ) -> Vec<&'e LifetimeArgument> {
        let (Event::Call {
            args,
            expands: false,
            ..
        }
        | Event::IndirectCall {
            args, ..
        }) = event
        else {
            return Vec::new();
        };
        let targets = self.call_targets(event);

        args.iter()
            .filter(|arg| self.compiler.ty.types.is_pointer(arg.ty))
            .filter(|arg| {
                let reads = |p: &super::ProcId| {
                    if arg.formal == 3 && address_query(self.compiler, *p, args) {
                        return false;
                    }

                    let Some(s) = all.get(p) else {
                        return !guaranteed;
                    };

                    if let Some(m) = s.memory {
                        if m.count
                            .and_then(|n| args.iter().find(|a| a.formal == usize::from(n)))
                            .and_then(|a| a.constant)
                            == Some(0)
                        {
                            return false;
                        }

                        if guaranteed
                            && m.count.is_some_and(|n| {
                                args.iter()
                                    .find(|a| a.formal == usize::from(n))
                                    .is_none_or(|a| a.constant.is_none())
                            })
                        {
                            return false;
                        }

                        return arg.formal < 8 && (m.reads | m.writes) & (1 << arg.formal) != 0;
                    }

                    if guaranteed {
                        s.reads.contains_key(&arg.formal)
                    } else {
                        s.may_reads.contains_key(&arg.formal)
                            || !self.compiler.pr.procs[p.0 as usize].lit.has_body()
                    }
                };

                if guaranteed {
                    !targets.unknown
                        && !targets.procedures.is_empty()
                        && targets.procedures.iter().all(reads)
                } else {
                    targets.unknown || targets.procedures.iter().any(reads)
                }
            })
            .collect()
    }

    /// An object's address, as opposed to the allocation that owns it. Tokens for two
    /// elements of one container must not collapse into the container's allocation token.
    pub(in crate::rules) fn object(&mut self, arg: &LifetimeArgument) -> Option<usize> {
        let target = self.compiler.ty.types.pointee(arg.ty)?;
        let value = value(arg)?;

        for def in self.values.get(&value).into_iter().flatten() {
            if let super::Def::Address(p) = def
                && self.places.types.get(p) == Some(&target)
            {
                return Some(*p);
            }
        }

        if let Some(p) = self.stored_address(value, &mut Seen::default())
            && self.places.types.get(&p) == Some(&target)
        {
            return Some(p);
        }

        let [super::Def::Load(slot, ty)] = self.values.get(&value)?.as_slice() else {
            return None;
        };

        if self.compiler.ty.types.pointee(*ty) != Some(target)
            || self.writes.get(slot).is_none_or(|w| w.len() != 1)
        {
            return None;
        }

        let p = self.places.project(*slot, super::Projection::Deref);

        self.places.types.insert(p, target);
        Some(p)
    }
}
