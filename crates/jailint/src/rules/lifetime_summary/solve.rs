//! Solves the summaries: callees before callers, and every fact about a procedure before
//! anything that calls it, so one pass over the program is enough.
use super::{
    Arc, Compiler, HashMap, HashSet, LifetimeBody, ProcId, Procs, Resolver, Summaries, Summary,
    prepared::Prepared, program::Calls, returning_blocks,
};

/// Finds some facts about a body: its summary with them, from the summary so far and those of
/// the procedures it calls.
type Pass = fn(&mut Resolver<'_>, Summary, &Procs) -> Summary;

/// In order: each reads what the ones before it found.
const PASSES: [Pass; 3] = [
    |body, summary, all| body.infer(summary, all),
    |body, summary, all| body.infer_writes(summary, all),
    |body, summary, all| body.infer_reads(summary, all),
];

impl Summaries {
    /// Solves the procedures of `valid`, or with `dirty` only the components with one in it:
    /// the others have their summaries already.
    pub(super) fn solve(
        &mut self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        calls: &Calls,
        dirty: Option<&HashSet<ProcId>>,
    ) {
        let started = jaic::platform::Stopwatch::start();

        self.sccs = calls.components.len();

        for component in calls.components.iter() {
            if dirty.is_some_and(|d| !component.iter().any(|p| d.contains(p))) {
                continue;
            }

            if jaic::interrupt::should_stop() {
                break;
            }

            // Only a procedure that calls itself reads what it is being solved for.
            let recursive =
                component.len() > 1 || calls.graph[&component[0]].contains(&component[0]);

            self.solve_component(compiler, valid, component, recursive);
        }

        // The pass was stopped: its summaries are thrown away.
        if jaic::interrupt::fired() {
            *self = Self::default();
            return;
        }

        if jacket_config::env::LIFETIME_STATS.is_set() {
            eprintln!(
                "lifetime-summary-stats bodies={} sccs={} iterations={} may={} guaranteed={} field_computes={} wall_ms={:.3}",
                valid.len(),
                self.sccs,
                self.iterations,
                self.procs.values().map(|s| s.may.len()).sum::<usize>(),
                self.procs
                    .values()
                    .map(|s| s.guaranteed.len())
                    .sum::<usize>(),
                super::return_may::FIELD_MAY_COMPUTES.load(std::sync::atomic::Ordering::Relaxed),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    fn solve_component(
        &mut self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        component: &[ProcId],
        recursive: bool,
    ) {
        let Self {
            procs,
            targets,
            allocators,
            iterations,
            ..
        } = self;

        // Whether each returns comes first: a call that does not return ends the paths that
        // every other fact is about. A cycle with no way out of it never returns.
        settle(component, recursive, procs, |id, mut summary, all| {
            if summary.normal_return == Some(false)
                && !returning_blocks(valid[&id], all, targets).is_empty()
            {
                summary.normal_return = Some(true);
            }

            summary
        });

        let mut resolvers: HashMap<ProcId, Resolver<'_>> = component
            .iter()
            .map(|&id| {
                let body = valid[&id];
                let prepared = Prepared::build(compiler, body, procs, targets);
                let resolver =
                    Resolver::from_prepared(compiler, body, &prepared, procs, targets, allocators);

                (id, resolver)
            })
            .collect();

        for pass in PASSES {
            settle(component, recursive, procs, |id, summary, all| {
                *iterations += 1;

                let resolver = resolvers.get_mut(&id).unwrap();

                // The summaries of its callees are done, but for those of the component.
                if recursive {
                    resolver.refresh_context(all);
                }

                pass(resolver, summary, all)
            });
        }
    }
}

/// Runs `pass` over the procedures of a component until, where they are recursive, it finds
/// nothing more.
fn settle(
    component: &[ProcId],
    recursive: bool,
    procs: &mut Procs,
    mut pass: impl FnMut(ProcId, Summary, &Procs) -> Summary,
) {
    loop {
        let mut changed = false;

        for &id in component {
            if jaic::interrupt::should_stop() {
                return;
            }

            let before = procs[&id].clone();
            let after = pass(id, (*before).clone(), procs);

            changed |= recursive && after != *before;
            procs.insert(id, Arc::new(after));
        }

        if !changed {
            return;
        }
    }
}
