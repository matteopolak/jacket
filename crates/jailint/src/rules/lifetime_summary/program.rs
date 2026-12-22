//! The summaries kept for one compile and updated after an edit: which procedures an edit
//! can have changed, the per-pass snapshots an update starts from, and the versions a lint
//! pass compares to reuse what it found (`crate::reuse`).
use std::sync::Arc;

use jaic::sema::procs::BodyState;
use jaic::shared::Lock;
use jaic::source::FileId;

use super::super::lifetime_targets::Universe;
use super::{
    BUILT, Compiler, HashMap, HashSet, LifetimeBody, ProcId, Procs, Summaries, allocators,
    contracts,
};

/// Whether a pass solves a component (callee-first group of procedures) again.
pub(super) type Wanted<'w> = &'w dyn Fn(&[ProcId]) -> bool;

/// What a build of the whole program keeps for the next update.
pub(super) struct Kept {
    /// `LifetimeBody::generation` of each procedure solved.
    pub(super) generations: HashMap<ProcId, u64>,
    pub(super) calls: Calls,
    /// Every summary after each pass but the last: normal return and definitions, writes,
    /// foreground reads, read queries.
    pub(super) stages: Vec<Procs>,
    /// `reads::needed` of the build, and the bodies that register the callbacks it starts from.
    pub(super) needed: HashSet<ProcId>,
    pub(super) registrars: HashSet<ProcId>,
    pub(super) named: Named,
    /// `records_made` when the generations were last found unchanged: while it stays so, no
    /// record changed (see `Summaries::unchanged`).
    pub(super) checked: std::sync::atomic::AtomicU64,
}

/// For each file, the procedures whose summary after some pass names its code by its span
/// (`Summary::files_named`).
pub(super) type Named = HashMap<FileId, Arc<HashSet<ProcId>>>;

/// The files `id`'s summary names after some pass of `stages` and `last`.
fn files_named(stages: &[Procs], last: &Procs, id: ProcId) -> HashSet<FileId> {
    stages
        .iter()
        .chain([last])
        .filter_map(|procs| procs.get(id))
        .flat_map(|summary| summary.files_named())
        .collect()
}

/// The `Named` of a pass that kept `stages` and left `last`. After an update, only the
/// summaries of those it seeded or solved again (`changed`, besides `Previous::dirty`) can
/// name others than they did: the rest are taken from the summaries before.
pub(super) fn named(
    stages: &[Procs],
    last: &Procs,
    previous: Option<(&Previous<'_>, HashSet<ProcId>)>,
) -> Named {
    let Some((previous, mut changed)) = previous else {
        let mut named = HashMap::<FileId, HashSet<ProcId>>::default();

        let ids: HashSet<ProcId> = stages
            .iter()
            .chain([last])
            .flat_map(|procs| procs.iter().map(|(&id, _)| id))
            .collect();

        for id in ids {
            for file in files_named(stages, last, id) {
                named.entry(file).or_default().insert(id);
            }
        }

        return named
            .into_iter()
            .map(|(file, ids)| (file, ids.into()))
            .collect();
    };

    changed.extend(previous.dirty.iter().chain(previous.seeded));
    let mut named = previous.kept.named.clone();

    for &id in &changed {
        let before = files_named(&previous.kept.stages, previous.last, id);
        let now = files_named(stages, last, id);

        for file in before.difference(&now) {
            if let Some(ids) = named.get_mut(file) {
                Arc::make_mut(ids).remove(&id);
            }
        }

        for &file in now.difference(&before) {
            Arc::make_mut(named.entry(file).or_default()).insert(id);
        }
    }

    named.retain(|_, ids| !ids.is_empty());

    // As finding them all again would.
    #[cfg(debug_assertions)]
    assert!(
        named == self::named(stages, last, None),
        "the files summaries name differ from finding them again"
    );

    named
}

/// The build an update starts from.
pub(super) struct Previous<'a> {
    /// The procedures solved again: the others keep what they had.
    pub(super) dirty: &'a HashSet<ProcId>,
    pub(super) kept: &'a Kept,
    /// The summaries as the build left them.
    pub(super) last: &'a Procs,
    /// The procedures seeded again (`contracts::seeded`).
    pub(super) seeded: &'a HashSet<ProcId>,
}

/// The procedure bodies whose record is that of the body the compile holds, or `None` when the
/// compile recorded no editor facts.
pub(super) fn valid_bodies(compiler: &Compiler) -> Option<HashMap<ProcId, &LifetimeBody>> {
    let facts = compiler.ed.facts()?;

    Some(
        facts
            .lifetime_bodies
            .iter()
            .filter(|&(&id, body)| holds(compiler, id, body))
            .map(|(&id, body)| (id, body))
            .collect(),
    )
}

/// The record of `id`'s body, if it is that of the body the compile holds.
pub(super) fn valid_body(compiler: &Compiler, id: ProcId) -> Option<&LifetimeBody> {
    let body = compiler.ed.facts()?.lifetime_bodies.get(&id)?;

    holds(compiler, id, body).then_some(body)
}

/// Whether `body` records the body the compile holds for `id`.
fn holds(compiler: &Compiler, id: ProcId, body: &LifetimeBody) -> bool {
    let proc = &compiler.pr.procs[id.0 as usize];

    proc.body_state == BodyState::Done && Arc::ptr_eq(&proc.lit, &body.syntax)
}

/// The procedures of `valid` that `id`'s body calls, directly or through a value.
fn callees(
    id: ProcId,
    body: &LifetimeBody,
    valid: &HashMap<ProcId, &LifetimeBody>,
    targets: &Universe,
) -> Vec<ProcId> {
    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .flat_map(|e| super::indirect::edges(e, id, targets))
        .filter(|p| valid.contains_key(p))
        .collect()
}

/// The calls among the procedures solved, shared by the updates that leave them as they were.
pub(super) struct Calls {
    /// Caller to callees.
    pub(super) graph: Arc<HashMap<ProcId, Vec<ProcId>>>,
    /// Callee to callers.
    callers: Arc<HashMap<ProcId, Vec<ProcId>>>,
    /// The strongly connected components, callees first.
    pub(super) components: Arc<Vec<Vec<ProcId>>>,
}

impl Calls {
    pub(super) fn build(valid: &HashMap<ProcId, &LifetimeBody>, targets: &Universe) -> Self {
        let graph: HashMap<_, _> = valid
            .iter()
            .map(|(&id, body)| (id, callees(id, body, valid, targets)))
            .collect();
        let mut callers: HashMap<ProcId, Vec<ProcId>> = HashMap::default();

        for (&caller, callees) in &graph {
            for &callee in callees {
                callers.entry(callee).or_default().push(caller);
            }
        }

        Self::with(graph, callers)
    }

    fn with(graph: HashMap<ProcId, Vec<ProcId>>, callers: HashMap<ProcId, Vec<ProcId>>) -> Self {
        let mut ids: Vec<_> = graph.keys().copied().collect();

        ids.sort_unstable_by_key(|id| id.0);

        Self {
            components: super::sccs(&ids, &graph).into(),
            graph: graph.into(),
            callers: callers.into(),
        }
    }

    /// `self` with the calls of `bodies` found again, for the same procedures: the tables are
    /// copied, and the components found again, only when those calls changed.
    fn update(
        &self,
        valid: &HashMap<ProcId, &LifetimeBody>,
        targets: &Universe,
        bodies: &HashSet<ProcId>,
    ) -> Self {
        let changed: Vec<(ProcId, Vec<ProcId>)> = bodies
            .iter()
            .filter_map(|id| valid.get_key_value(id))
            .map(|(&id, body)| (id, callees(id, body, valid, targets)))
            .filter(|(id, now)| self.graph.get(id) != Some(now))
            .collect();

        if changed.is_empty() {
            return Self {
                graph: self.graph.clone(),
                callers: self.callers.clone(),
                components: self.components.clone(),
            };
        }

        let mut graph = (*self.graph).clone();
        let mut callers = (*self.callers).clone();

        for (id, now) in changed {
            for callee in graph.insert(id, now.clone()).unwrap_or_default() {
                if let Some(of) = callers.get_mut(&callee) {
                    of.retain(|&c| c != id);
                }
            }

            for callee in now {
                callers.entry(callee).or_default().push(id);
            }
        }

        Self::with(graph, callers)
    }

    /// `roots` and every caller of one, directly or not, by the calls of `self` or `other`.
    fn closure(&self, other: &Self, mut roots: Vec<ProcId>) -> HashSet<ProcId> {
        let mut found = HashSet::default();

        while let Some(id) = roots.pop() {
            if found.insert(id) {
                roots.extend(
                    [&self.callers, &other.callers]
                        .into_iter()
                        .filter_map(|callers| callers.get(&id))
                        .flatten(),
                );
            }
        }

        found
    }
}

/// The last `Summaries::version` given out.
static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A new `Summaries::version`.
pub(super) fn next_version() -> u64 {
    VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// The lifetime summaries of one compile, the costly part of a lint pass, built when a rule
/// first needs them. Give every pass over a compile the same value (clones share) and the
/// summaries are built once: they cover the whole program, so they answer for any file of it.
/// They are built again when the program's procedures changed since, as lowering library
/// bodies adds some; for the whole program, when a body was checked again
/// (`Compiler::ide_replace_body`) or its file rebased (see [`ProgramSummaries::moved`]), only
/// the summaries that can have changed are (`Summaries::update`).
#[derive(Clone)]
pub struct ProgramSummaries(Arc<Shared>);

struct Shared {
    /// Cover only the files of the pass that builds them: cheaper for a pass that runs once.
    whole: bool,
    held: Lock<Option<(Built, Arc<Summaries>)>>,
    /// The files whose spans moved since the held summaries were built.
    moved: Lock<HashSet<jaic::source::FileId>>,
    /// What the last pass over each file kept for the next (whole program only).
    findings: Lock<HashMap<jaic::source::FileId, crate::reuse::Kept>>,
    /// What `unused_import` learned of the program's files.
    imports: crate::ImportFacts,
}

/// What the summaries held were built from.
#[derive(PartialEq)]
struct Built {
    procedures: usize,
    entry_module: Option<jaic::sema::ModuleId>,
}

impl ProgramSummaries {
    /// Summaries for the whole program, to share between passes.
    pub fn new() -> Self {
        Self(Arc::new(Shared {
            whole: true,
            held: Lock::default(),
            moved: Lock::default(),
            findings: Lock::default(),
            imports: crate::ImportFacts::default(),
        }))
    }

    /// Summaries for one pass over `files` only; not for sharing with a pass over others.
    pub(crate) fn for_one_pass() -> Self {
        Self(Arc::new(Shared {
            whole: false,
            held: Lock::default(),
            moved: Lock::default(),
            findings: Lock::default(),
            imports: crate::ImportFacts::default(),
        }))
    }

    /// The spans of `file` moved (`Compiler::ide_rebase_file`). The next `get` updates the
    /// summaries: the program-wide tables, which hold spans, are built again, and only a
    /// summary whose chain names the file's code by its span (`Site::At`) is solved again; the
    /// others name code relative to procedure headers, which moved with it.
    pub fn moved(&self, file: jaic::source::FileId) {
        self.0.moved.borrow_mut().insert(file);
    }

    /// The summaries of `compiler`'s program, built now unless held, or updated from those
    /// held. A build that an interrupt cut short is returned to the pass that will be
    /// discarded, but not held.
    pub(in crate::rules) fn get(
        &self,
        compiler: &Compiler,
        files: &HashSet<jaic::source::FileId>,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Arc<Summaries> {
        let now = Built {
            procedures: compiler.pr.procs.len(),
            entry_module,
        };

        // A stopped pass is thrown away, whatever it reads: solving anything for it is waste,
        // and a rule asks once per call it looks at.
        if jaic::interrupt::fired() {
            return match &*self.0.held.borrow() {
                Some((_, held)) => held.clone(),
                None => Arc::default(),
            };
        }

        let moved = self.0.moved.borrow().clone();
        let updated = match &*self.0.held.borrow() {
            Some((built, held)) if *built == now && held.unchanged(compiler, &moved) => {
                return held.clone();
            }
            Some((built, held)) if built.entry_module == entry_module => {
                held.update(compiler, entry_module, &moved)
            }
            _ => None,
        };

        // An update solves what a build would: checked in every debug run that updates.
        #[cfg(debug_assertions)]
        if let Some(updated) = &updated
            && !jaic::interrupt::fired()
        {
            let built = crate::rules::lifetime_targets::uncounted(|| {
                Summaries::build_for(compiler, &HashSet::default(), entry_module)
            });

            if !jaic::interrupt::fired() {
                assert!(
                    updated.procs == built.procs
                        && updated.compile_time.only == built.compile_time.only
                        && updated.compile_time.frozen == built.compile_time.frozen,
                    "updated lifetime summaries differ from a build: {:?}",
                    built
                        .procs
                        .iter()
                        .filter(|&(&id, s)| updated.procs.get(id) != Some(s))
                        .map(|(id, _)| compiler.pr.procs[id.0 as usize].name.as_str())
                        .collect::<Vec<_>>()
                );
            }
        }

        let built = Arc::new(updated.unwrap_or_else(|| {
            let none = HashSet::default();

            Summaries::build_for(
                compiler,
                if self.0.whole {
                    &none
                } else {
                    files
                },
                entry_module,
            )
        }));

        if !jaic::interrupt::fired() {
            *self.0.held.borrow_mut() = Some((now, built.clone()));
            self.0.moved.borrow_mut().clear();
        }

        built
    }

    /// What the last pass over `file` kept, taken.
    pub(crate) fn take_findings(&self, file: jaic::source::FileId) -> Option<crate::reuse::Kept> {
        self.0.findings.borrow_mut().remove(&file)
    }

    /// Keep what a pass over `file` found for the next one; only summaries of the whole
    /// program are shared between passes.
    pub(crate) fn keep_findings(&self, file: jaic::source::FileId, kept: crate::reuse::Kept) {
        if self.0.whole {
            self.0.findings.borrow_mut().insert(file, kept);
        }
    }

    /// What `unused_import` learned of the program's files, which the quick pass
    /// (`crate::lint_meaning`) shares with the full one.
    pub fn imports(&self) -> &crate::ImportFacts {
        &self.0.imports
    }

    /// The summaries if a rule already built them.
    pub(in crate::rules) fn built(&self) -> Option<Arc<Summaries>> {
        self.0.held.borrow().as_ref().map(|(_, held)| held.clone())
    }
}

impl Default for ProgramSummaries {
    fn default() -> Self {
        Self::new()
    }
}

impl Summaries {
    /// Whether the pass was stopped: its summaries are thrown away, and the solve ends at the
    /// stage it was in rather than begin the next.
    pub(super) fn stopped(&mut self) -> bool {
        if jaic::interrupt::fired() {
            *self = Self::default();
        }

        jaic::interrupt::fired()
    }

    /// The procedures of `valid` outside `dirty` take their summaries from `stage`. Those with
    /// no body are never solved, so `stage` holds theirs as the summaries do, but for those
    /// this update seeded again: the summaries are `stage` with what `dirty` and those hold.
    pub(super) fn restore(
        &mut self,
        valid: &HashMap<ProcId, &LifetimeBody>,
        previous: &Previous<'_>,
        dirty: &HashSet<ProcId>,
        stage: &Procs,
    ) {
        let seeded = previous.seeded.iter().filter(|id| !valid.contains_key(id));
        let restored = stage.with(&self.procs, dirty.iter().chain(seeded).copied());

        // As setting each of `valid` but `dirty` from `stage` would.
        #[cfg(debug_assertions)]
        {
            let mut all = self.procs.clone();

            for &id in valid.keys().filter(|id| !dirty.contains(id)) {
                all.insert(id, stage[&id].clone());
            }

            assert!(
                all == restored,
                "a restore differs from setting each summary"
            );
        }

        self.procs = restored;
    }

    /// The tables every summary reads: call sites, value targets, compile-time-only
    /// procedures. With `last`, summaries of the same procedures before the bodies `edited`
    /// changed: the tables those edits cannot have changed are taken from it.
    pub(super) fn program_wide(
        &mut self,
        compiler: &Compiler,
        valid: &HashMap<ProcId, &LifetimeBody>,
        entry_module: Option<jaic::sema::ModuleId>,
        last: Option<(&Self, &HashSet<ProcId>)>,
        globals: Option<crate::rules::lifetime_targets::globals::Globals>,
    ) {
        let kept = last.and_then(|(last, edited)| {
            if last.targets.still(compiler, valid, edited) {
                return Some(last.targets.clone());
            }

            let updated = last
                .targets
                .updated(compiler, valid, edited, entry_module)?;

            // An update finds what a build would: checked in every debug run that updates.
            #[cfg(debug_assertions)]
            {
                let same = updated.same(&Universe::build(compiler, valid, entry_module, None));

                // A stop cuts the build short, also one that arrives during it.
                assert!(
                    same || jaic::interrupt::fired(),
                    "updated call targets differ from a build"
                );
            }

            Some(updated.into())
        });

        self.targets = kept.unwrap_or_else(|| {
            crate::rules::lifetime_targets::count_build();
            Universe::build(compiler, valid, entry_module, globals).into()
        });
        self.compile_time = match last {
            Some((last, edited))
                if Arc::ptr_eq(&self.targets, &last.targets)
                    && last.compile_time.still(
                        compiler,
                        &self.targets,
                        entry_module,
                        valid,
                        edited,
                    ) =>
            {
                last.compile_time.clone()
            }
            _ => super::execution::CompileTime::find(compiler, &self.targets, entry_module),
        };
    }

    /// Whether nothing the summaries were built from changed: always, for a build that kept
    /// nothing (see `update`).
    pub(super) fn unchanged(
        &self,
        compiler: &Compiler,
        moved: &HashSet<jaic::source::FileId>,
    ) -> bool {
        let Some(kept) = &self.kept else {
            return true;
        };

        if !moved.is_empty() {
            return false;
        }

        // Asked once per call a rule looks at: compare the records only after some were made.
        let made = jaic::ide::lifetimes::records_made();

        if kept.checked.load(std::sync::atomic::Ordering::Relaxed) == made {
            return true;
        }

        let unchanged = valid_bodies(compiler).is_some_and(|valid| {
            valid.len() == kept.generations.len()
                && valid
                    .iter()
                    .all(|(id, body)| kept.generations.get(id) == Some(&body.generation))
        });

        if unchanged {
            kept.checked
                .store(made, std::sync::atomic::Ordering::Relaxed);
        }

        unchanged
    }

    /// The summaries after the program changed in a few bodies: those of procedures that
    /// cannot have changed are taken from `self`, the others solved again. A procedure's
    /// summary depends on its body, on what the program-wide tables say about it, and on its
    /// callees' summaries; every pass works callee-first. So the procedures to solve again are
    /// those whose body record changed (`LifetimeBody::generation`), whose program-wide facts
    /// changed, whose chains name code of a file in `moved` by its span (see `Site`), and
    /// every caller of one, directly or not.
    /// `None` when `self` kept nothing to update from, or the allocators changed (a
    /// program-wide input every summary reads): build again.
    pub(super) fn update(
        &self,
        compiler: &Compiler,
        entry_module: Option<jaic::sema::ModuleId>,
        moved: &HashSet<jaic::source::FileId>,
    ) -> Option<Self> {
        let kept = self.kept.as_deref()?;
        let valid = valid_bodies(compiler)?;
        let allocators = allocators::Allocators::build(compiler, &valid);

        if allocators != self.allocators {
            return None;
        }

        BUILT.set(BUILT.get() + 1);
        let edited: HashSet<ProcId> = valid
            .iter()
            .filter(|(id, body)| kept.generations.get(id) != Some(&body.generation))
            .map(|(&id, _)| id)
            .collect();
        let same = valid.len() == kept.generations.len()
            && valid.keys().all(|id| kept.generations.contains_key(id));
        // For the same procedures, only those solved again, and those whose memory effects
        // changed, are seeded again (below).
        let mut all = if same {
            Summaries::default()
        } else {
            contracts::seed(compiler, &valid, None)
        };
        let mut seeded: HashSet<ProcId> = if same {
            HashSet::default()
        } else {
            compiler.pr.ids().collect()
        };

        all.allocators = allocators;
        all.program_wide(
            compiler,
            &valid,
            entry_module,
            same.then_some((self, &edited)),
            None,
        );
        let mut roots: Vec<ProcId> = self.targets.differences(&all.targets)?;
        // A procedure that became solvable, or stopped being one, changes the calls of others.
        let calls = if same {
            let bodies = roots.iter().chain(&edited).copied().collect();

            kept.calls.update(&valid, &all.targets, &bodies)
        } else {
            Calls::build(&valid, &all.targets)
        };

        roots.extend(edited.iter().copied());
        roots.extend(kept.generations.keys().filter(|id| !valid.contains_key(id)));
        roots.extend(
            (self.compile_time.only)
                .symmetric_difference(&all.compile_time.only)
                .chain((self.compile_time.frozen).symmetric_difference(&all.compile_time.frozen)),
        );
        let closure = |roots| calls.closure(&kept.calls, roots);
        // What changed besides spans, and what is solved again: besides, a summary whose chain
        // names code of a moved file by its span (`Site::At`, code from another file than the
        // procedure's), which the move left behind. A summary names its own procedure's code,
        // and its callees', relative to their headers, which moved with them.
        let changed = closure(roots.clone());

        roots.extend(
            moved
                .iter()
                .filter_map(|file| kept.named.get(file))
                .flat_map(|ids| ids.iter()),
        );
        let dirty = closure(roots);

        if same {
            let memory = contracts::Memory::find(
                &valid,
                self.memory
                    .bodies
                    .iter()
                    .filter(|id| !edited.contains(id))
                    .chain(&edited)
                    .copied(),
            );
            let callees = memory.callees.keys().chain(self.memory.callees.keys());
            let reseed: HashSet<ProcId> = callees
                .filter(|id| memory.callees.get(id) != self.memory.callees.get(id))
                .chain(&dirty)
                .copied()
                .collect();

            all.procs.clone_from(&self.procs);

            for id in compiler.pr.ids() {
                if reseed.contains(&id) || !all.procs.contains_key(id) {
                    all.procs
                        .insert(id, contracts::seeded(compiler, &valid, id, &memory).into());
                    seeded.insert(id);
                }
            }

            all.memory = memory;
        }

        all.version = next_version();
        all.rebuilt = self.rebuilt;
        all.solve(
            compiler,
            &valid,
            calls,
            Some(Previous {
                dirty: &dirty,
                kept,
                last: &self.procs,
                seeded: &seeded,
            }),
            true,
        );
        // A procedure that joined or left those with read summaries has other ones.
        let needed = all.kept.as_ref().map(|now| &now.needed);
        let read_changed = needed
            .into_iter()
            .flat_map(|needed| needed.symmetric_difference(&kept.needed));

        all.changed_at.clone_from(&self.changed_at);
        all.changed_at.extend(
            changed
                .iter()
                .chain(read_changed)
                .map(|&id| (id, all.version)),
        );
        Some(all)
    }

    /// Whether the summary of `proc` may have changed, besides its spans, since the summaries
    /// of `version`: the build or an update of these summaries (see [`Summaries::version`]).
    /// With no `proc`, whether any summary changed.
    pub(crate) fn changed_since(&self, proc: Option<ProcId>, version: u64) -> bool {
        self.rebuilt > version
            || match proc {
                Some(proc) => self.changed_at.get(&proc).is_some_and(|&at| at > version),
                None => self.changed_at.values().any(|&at| at > version),
            }
    }
}
