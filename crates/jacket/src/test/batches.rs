//! The doc examples and golden programs of a run that are built together (see `shared`). Each
//! group builds the first time one of its cases is run, so the groups build in parallel with
//! each other and with the cases that need no group.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use super::jobs::case_toolchain;
use super::options::TestOptions;
use super::shared::{Shared, Task};
use super::{Kind, Plan, doctest, golden};

struct Lazy {
    root: usize,
    task: Task,
    built: OnceLock<Shared>,
}

pub(super) struct Batches {
    groups: Vec<Lazy>,
    /// For each case in a group: the group, and its place in it.
    of_case: BTreeMap<usize, (usize, usize)>,
    none: Shared,
}

impl Batches {
    /// The groups for the cases `to_run`.
    pub(super) fn plan(plan: &Plan, to_run: &[usize]) -> Self {
        let mut docs: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); plan.roots.len()];
        let mut goldens: Vec<Vec<(usize, PathBuf, &TestOptions)>> =
            vec![Vec::new(); plan.roots.len()];

        for &index in to_run {
            let case = &plan.cases[index];

            match (case.doc, case.kind) {
                (Some(doc), _) => {
                    docs[case.root].insert(doc, index);
                }
                (None, Kind::Golden) => {
                    goldens[case.root].push((index, case.file.clone(), &case.options));
                }
                _ => {}
            }
        }

        let mut out = Self {
            groups: Vec::new(),
            of_case: BTreeMap::new(),
            none: Shared::default(),
        };

        // Programs measured for coverage report what they ran when they exit, each on its own.
        if plan.coverage.is_some() {
            return out;
        }

        let toolchain = case_toolchain(plan, None);

        for root in 0..plan.roots.len() {
            let work = plan.work.join(format!("batch-{root}"));
            let wanted: Vec<usize> = docs[root].keys().copied().collect();
            let mut tasks: Vec<(Task, bool)> = Vec::new();

            if wanted.len() > 1 {
                for task in doctest::batch_tasks(
                    &plan.roots[root].docs,
                    &wanted,
                    &plan.roots[root].module,
                    &toolchain,
                    &work,
                ) {
                    tasks.push((task, true));
                }
            }

            for task in golden::tasks(&goldens[root], &toolchain, &work) {
                tasks.push((task, false));
            }

            for (task, is_doc) in tasks {
                let id = out.groups.len();

                for (rank, unit) in task.units().iter().enumerate() {
                    let case = if is_doc {
                        docs[root][&unit.index]
                    } else {
                        unit.index
                    };

                    out.of_case.insert(case, (id, rank));
                }

                out.groups.push(Lazy {
                    root,
                    task,
                    built: OnceLock::new(),
                });
            }
        }

        out
    }
}

impl Plan {
    /// What was built together with case `case`: the group it is in, built now if no worker
    /// has needed it yet.
    pub(super) fn shared(&self, case: usize) -> &Shared {
        let Some(batches) = self.batches.get() else {
            static EMPTY: Shared = Shared::EMPTY;

            return &EMPTY;
        };
        let Some(&(id, _)) = batches.of_case.get(&case) else {
            return &batches.none;
        };
        let group = &batches.groups[id];

        group.built.get_or_init(|| {
            let toolchain = case_toolchain(self, None);
            let mut shared = Shared::default();

            for done in group.task.build(
                &self.root_flags[group.root],
                &toolchain,
                &self.roots[group.root].dir,
            ) {
                shared.add(done);
            }

            shared
        })
    }

    /// The case's place in its group (0 for a case in none).
    pub(super) fn batch_rank(&self, case: usize) -> usize {
        self.batches
            .get()
            .and_then(|batches| batches.of_case.get(&case))
            .map_or(0, |&(_, rank)| rank)
    }
}
