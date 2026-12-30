//! Ordinary calls need only the finite set of arguments whose pointees are read.
//! Detailed capture paths are solved separately for asynchronous callbacks.
use jaic::ide::lifetimes::LifetimeOperand;
use jaic::intern::Sym;
use jaic::sema::Compiler;

use super::{Event, HashMap, HashSet, Path, ProcId, Procs, Resolver, Root, Summary};
use crate::rules::lifetime_summary::Seen;
use crate::rules::lifetime_summary::{BlockEffects, Effect, Kind, Summaries, acyclic, guaranteed};

/// The member names at the start of `steps`, and whether `steps` ends there.
fn leading_members(steps: &[super::super::Step]) -> (Vec<Sym>, bool) {
    let chain: Vec<Sym> = steps
        .iter()
        .map_while(|step| match step {
            super::super::Step::Field(name) => Some(*name),
            _ => None,
        })
        .collect();
    let complete = chain.len() == steps.len();

    (chain, complete)
}

/// Adds `chain` to the member chains read through a parameter, of which none starts with another:
/// reading a member reads what it holds. So what a body reads does not depend on the order the
/// procedures that call each other were solved in. Whether `chains` changed.
fn read_chain(chains: &mut HashSet<Vec<Sym>>, chain: Vec<Sym>) -> bool {
    if (0..=chain.len()).any(|n| chains.contains(&chain[..n])) {
        return false;
    }

    chains.retain(|c| !c.starts_with(&chain));
    chains.insert(chain)
}

impl Resolver<'_> {
    /// The parameter an event reads through, and the member chain it reads.
    fn foreground_direct(&self, event: &Event, all: &Procs) -> Option<(usize, Vec<Sym>)> {
        let (path, member) = match event {
            Event::ReadMemory {
                value, ..
            } => (self.value(*value, all), None),
            Event::Field {
                base: LifetimeOperand::Value(value),
                indirect: true,
                name,
                ..
            } => (self.value(*value, all), Some(*name)),
            Event::Field {
                base: LifetimeOperand::Place(value),
                base_ty,
                indirect: true,
                name,
                ..
            } => {
                let p = self.places.existing(*value, *base_ty)?;

                if let Some((formal, _)) = self.params.get(&p) {
                    (
                        Some(Path {
                            root: Root::Parameter(*formal),
                            steps: Vec::new(),
                        }),
                        Some(*name),
                    )
                } else {
                    let [value] = self.writes.get(&p)?.as_slice() else {
                        return None;
                    };
                    (self.value(*value, all), Some(*name))
                }
            }
            _ => return None,
        };
        let path = path?;
        let Root::Parameter(formal) = path.root else {
            return None;
        };
        let (mut chain, complete) = leading_members(&path.steps);

        if complete && let Some(name) = member {
            chain.push(name);
        }

        Some((formal, chain))
    }

    /// The member chains a call may read through `arg`, from what its targets read; `None` when
    /// any target is unknown or reads the whole pointee. A target not yet found to read through
    /// `arg` reads nothing: `solve` asks again when that changes.
    pub(in crate::rules) fn read_members(
        &self,
        event: &Event,
        arg: &super::super::LifetimeArgument,
        all: &Procs,
    ) -> Option<Vec<Vec<Sym>>> {
        let targets = self.call_targets(event);

        if targets.unknown || targets.procedures.is_empty() {
            return None;
        }

        let mut chains = Vec::new();

        for &proc in &targets.procedures {
            let summary = all.get(proc)?;

            if let Some(known) = summary.read_members.get(&arg.formal) {
                chains.extend(known.iter().cloned());
            } else if summary.memory.is_some()
                || !self.compiler.pr.procs[proc.0 as usize].lit.has_body()
            {
                return None;
            }
        }

        (!chains.iter().any(Vec::is_empty)).then_some(chains)
    }

    /// What a body reads through its parameters, per block: the parameter and member chain.
    fn foreground_facts(&self, all: &Procs, must: bool) -> Vec<Vec<(usize, Vec<Sym>)>> {
        self.body
            .blocks
            .iter()
            .map(|block| {
                let mut facts = Vec::new();

                for event in &block.events {
                    facts.extend(self.foreground_direct(event, all));

                    for arg in self.read_arguments(event, all, must) {
                        let Some(Path {
                            root: Root::Parameter(formal),
                            steps,
                        }) = self.argument_trace(arg, all, &mut Seen::default(), 0)
                        else {
                            continue;
                        };
                        let (prefix, complete) = leading_members(&steps);

                        match self.read_members(event, arg, all).filter(|_| complete) {
                            Some(chains) => facts.extend(chains.into_iter().map(|chain| {
                                (formal, prefix.iter().copied().chain(chain).collect())
                            })),
                            None => facts.push((formal, prefix)),
                        }
                    }
                }

                facts
            })
            .collect()
    }

    fn foreground_reads(&self, all: &Procs) -> HashSet<usize> {
        let effects: Vec<_> = self
            .foreground_facts(all, true)
            .into_iter()
            .map(|facts| {
                facts
                    .into_iter()
                    .map(|(formal, _)| formal)
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .map(|formal| {
                        (
                            Effect {
                                target: Path {
                                    root: Root::Parameter(formal),
                                    steps: Vec::new(),
                                },
                                kind: Kind::Unknown,
                                guard: None,
                            },
                            Vec::new(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let candidates: HashSet<_> = effects.iter().flatten().map(|(e, _)| e.clone()).collect();
        let located = BlockEffects::new(&effects);

        candidates
            .into_iter()
            .filter(|e| guaranteed(self.body, &located, e).is_some())
            .filter_map(|e| match e.target.root {
                Root::Parameter(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    /// The parameters this body may read, and every member chain it may read through each.
    fn foreground_may(&self, all: &Procs) -> (HashSet<usize>, HashMap<usize, HashSet<Vec<Sym>>>) {
        let mut formals = HashSet::default();
        let mut members = HashMap::<usize, HashSet<Vec<Sym>>>::default();

        for (formal, chain) in self.foreground_facts(all, false).into_iter().flatten() {
            formals.insert(formal);
            read_chain(members.entry(formal).or_default(), chain);
        }

        (formals, members)
    }
}

pub(in crate::rules) fn solve<'a>(
    cache: &mut super::super::prepared::Cache<'a>,
    compiler: &'a Compiler,
    valid: &HashMap<ProcId, &'a jaic::ide::lifetimes::LifetimeBody>,
    graph: &HashMap<ProcId, Vec<ProcId>>,
    all: &mut Summaries,
    components: &[Vec<ProcId>],
    wanted: super::super::Wanted<'_>,
) {
    for component in components.iter().filter(|c| wanted(c)) {
        if jaic::interrupt::should_stop() {
            return;
        }

        let once = acyclic(component, graph);
        let mut resolvers = HashMap::default();

        loop {
            let mut changed = false;

            for id in component {
                let resolver = resolvers.entry(*id).or_insert_with(|| {
                    Resolver::cached(
                        cache,
                        compiler,
                        *id,
                        valid[id],
                        &all.procs,
                        &all.targets,
                        &all.allocators,
                    )
                });
                let must = resolver.foreground_reads(&all.procs);
                let (may, members) = resolver.foreground_may(&all.procs);
                let summary = std::sync::Arc::make_mut(all.procs.get_mut(id).unwrap());
                let size = |s: &Summary| s.read_formals.len() + s.may_read_formals.len();
                let before = size(summary);

                summary.read_formals.extend(must);
                summary.may_read_formals.extend(may);

                for (formal, chains) in members {
                    let known = summary.read_members.entry(formal).or_default();

                    for chain in chains {
                        changed |= read_chain(known, chain);
                    }
                }

                changed |= before != size(summary);
            }

            if !changed || once {
                break;
            }
        }
    }
}
