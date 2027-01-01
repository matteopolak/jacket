//! Draining queued bodies and lowering everything reachable from a root.
use super::model::{BodyState, ProcTarget};
use crate::diagnostics::Code;
use crate::fxhash::HashSet;
use crate::ide::Recorder;
use crate::sema::ProcState;
use crate::sema::scope::ScopeKind;
use crate::sema::{Compiler, Diagnostic, ProcId, Result, Sym, ir};
use crate::types::StructId;

/// What `drain_bodies` keeps: the bodies that failed, each with what it waits for, and those
/// that failed after compile-time code ran.
#[derive(Default)]
pub(in crate::sema) struct DrainPass {
    waiters: Waiters,
    final_failures: Vec<(ProcId, Box<Diagnostic>)>,
}

/// A body that failed, and the change that may let it succeed.
struct Waiting {
    id: ProcId,
    error: Box<Diagnostic>,
    /// The names its lookups missed, when it failed for want of a name: it is tried again when
    /// one of them is declared. `None`: it failed some other way, so any change to what a lookup
    /// sees may repair it.
    names: Option<Vec<Sym>>,
    /// `ProcState::layouts_done` when it failed for want of a constant a struct has not declared
    /// yet: what a struct's `#insert` declares may need another struct laid out, so it is tried
    /// again when any struct is. `None`: it failed some other way.
    layouts_at: Option<u64>,
    /// `source_epoch` when it failed: a source, file, module or compile-time run since may have
    /// brought what it needs, whatever it missed.
    epoch: u64,
    /// How much of `ProcState::declared_log` there was when it failed: what its own attempt
    /// declared does not count.
    log_at: usize,
    /// How many scopes there were when it failed: a change to a scope made since is not one its failed
    /// lookups can have seen, so it does not repair it.
    scopes_at: usize,
}

/// The failed bodies of one drain, in the order they failed.
#[derive(Default)]
struct Waiters {
    entries: Vec<Waiting>,
}

impl Waiters {
    /// The bodies a change since they failed lets try again, no longer waiting.
    fn wake(&mut self, c: &Compiler) -> Vec<ProcId> {
        let log = &c.pr.declared_log;
        let epoch = c.source_epoch();
        let mut woken = Vec::new();

        self.entries.retain_mut(|waiting| {
            let since = &log[waiting.log_at..];
            let wakes = waiting.epoch != epoch
                || waiting
                    .layouts_at
                    .is_some_and(|laid| laid != c.pr.layouts_done)
                || since.iter().any(|(entry, scope)| {
                    (scope.0 as usize) < waiting.scopes_at
                        && match (entry, &waiting.names) {
                            (None, _) => true,
                            (Some(_), None) => true,
                            (Some(declared), Some(names)) => names.contains(declared),
                        }
                });

            waiting.log_at = log.len();

            if wakes {
                woken.push(waiting.id);
            }

            !wakes
        });

        woken
    }

    /// Every waiting body, for sources a metaprogram added: they may declare anything.
    fn wake_all(&mut self) -> Vec<ProcId> {
        self.entries.drain(..).map(|waiting| waiting.id).collect()
    }
}

impl Compiler {
    /// Lower the body `id` just taken from the queue, noting how it went in `pass`.
    pub(in crate::sema) fn drain_one(&mut self, id: ProcId, pass: &mut DrainPass) {
        if self.proc(id).body_state != BodyState::Queued {
            return;
        }

        let traps = self.ct.traps;
        let missed = self.pr.missed_names.len();

        match self.lower_body(id) {
            Ok(()) => {}
            Err(e) if self.ct.traps != traps => pass.final_failures.push((id, e)),
            Err(e) => {
                let waiting = self.waiting_for(id, e, missed);

                pass.waiters.entries.push(waiting);
            }
        }

        self.pr.missed_names.truncate(missed);
    }

    /// The record of body `id` failing with `error`, `missed` being how many names lookups had
    /// missed when it began: what it waits for, which is the one place a failure's cause is
    /// worked out. A body that failed for want of a name waits for that name; any other failure
    /// waits for something a lookup sees to change.
    fn waiting_for(&self, id: ProcId, error: Box<Diagnostic>, missed: usize) -> Waiting {
        let names = (error.code == Code::UnknownIdentifier && self.pr.missed_names.len() > missed)
            .then(|| {
                let mut names = self.pr.missed_names[missed..].to_vec();

                names.sort_unstable();
                names.dedup();
                names
            });

        Waiting {
            id,
            layouts_at: (error.code == Code::StructTypeNoConstant).then_some(self.pr.layouts_done),
            error,
            names,
            epoch: self.source_epoch(),
            log_at: self.pr.declared_log.len(),
            scopes_at: self.ns.scopes.len(),
        }
    }

    /// Lower the bodies of the program's own sources that can be lowered now, reached or not;
    /// a body that cannot yet stays queued.
    /// `dead_code_elimination = .ALL` asks for only what the program reaches, so nothing is
    /// lowered early.
    pub fn lower_source_bodies(&mut self) {
        // Parked bodies are tried again once something they may wait for has happened.
        if self.options.dead_code() != crate::sema::DeadCode::All
            && (self.queue_source_bodies() || !self.pr.parked_bodies.is_empty())
        {
            self.lower_ready_bodies();
            let _ = self.pull_workspace_sources();
        }
    }

    /// How many declarations and procedure bodies still wait to be checked.
    pub(crate) fn items_waiting(&self) -> usize {
        let bodies: HashSet<ProcId> = self
            .pr
            .body_queue
            .iter()
            .chain(&self.pr.parked_bodies)
            .copied()
            .filter(|&id| self.proc(id).body_state == BodyState::Queued)
            .collect();

        self.meta.export.unresolved.len() + bodies.len()
    }

    /// Queue the bodies of the procedures the program's own sources declare, reached or not;
    /// an imported module's procedures wait until something calls them.
    /// A body that needs a name another body adds
    /// (`add_build_string` in a macro) cannot wait for that body to be reached from the entry
    /// point: it is checked first and fails. Returns whether anything was queued.
    pub(in crate::sema) fn queue_source_bodies(&mut self) -> bool {
        let mut queued = false;

        while self.pr.source_bodies_scanned < self.ns.entities.len() {
            let id = crate::sema::EntityId(self.pr.source_bodies_scanned as u32);

            self.pr.source_bodies_scanned += 1;

            let entity = self.entity(id);
            let crate::sema::scope::EntityKind::Decl {
                decl,
                index,
            } = &entity.kind
            else {
                continue;
            };
            let scope = self.scope(entity.scope);

            // Asked first: reading the value of a module's declaration would parse it.
            if Some(scope.module) != self.ns.main_module
                || !matches!(
                    scope.kind,
                    crate::sema::scope::ScopeKind::Module | crate::sema::scope::ScopeKind::File
                )
            {
                continue;
            }

            let is_proc = *index == 0
                && decl.names.len() == 1
                && decl.value.get().is_some_and(|value| {
                    matches!(
                        &value.kind,
                        crate::ast::ExprKind::Proc(lit) if lit.has_body()
                    )
                });

            if !is_proc {
                continue;
            }

            if let Ok(crate::sema::scope::Resolved::Proc(p)) = self.resolve_entity(id)
                && !self.proc(p).is_poly
                && !self.proc(p).is_macro
                && self.proc(p).body_state == BodyState::NotNeeded
            {
                let span = self.proc(p).span;

                queued |= self.proc_func(p, span).is_ok();
            }
        }

        queued
    }

    /// Lower all queued procedure bodies.
    /// A body that fails waits for what it needs: when it failed for want of a name, until that
    /// name is declared (one lowered later may declare it, `#insert,scope(...)` into a file);
    /// otherwise until what a lookup sees changes. Nothing is tried again because some other body
    /// was lowered. When nothing is left to run, the first error is reported.
    pub fn drain_bodies(&mut self) -> Result<()> {
        self.pr.unpark_bodies();
        self.pr.waiting_depth += 1;

        let result = self.drain_waiting();

        self.pr.waiting_depth -= 1;

        if self.pr.waiting_depth == 0 {
            self.pr.declared_log.clear();
            self.pr.missed_names.clear();
        }

        result
    }

    fn drain_waiting(&mut self) -> Result<()> {
        // Bodies whose compile-time code ran and failed: a retry would run it again on top of
        // what the failed run left behind, so they are final.
        let mut pass = DrainPass {
            waiters: Waiters::default(),
            final_failures: Vec::new(),
        };

        loop {
            while let Some(id) = self.pr.body_queue.pop() {
                self.drain_one(id, &mut pass);
            }

            // A body that ran compile-time code may have added source (`add_build_string` in a
            // macro): the bodies that failed for lack of it are tried again, and its own
            // declarations are checked even when nothing failed.
            let added = self.pull_workspace_sources()?;
            let woken = if added {
                pass.waiters.wake_all()
            } else {
                pass.waiters.wake(self)
            };

            if added || !woken.is_empty() {
                self.pr.body_queue.extend(woken.into_iter().rev());
                continue;
            }

            if pass.waiters.entries.is_empty() && pass.final_failures.is_empty() {
                return Ok(());
            }

            // Stuck: a body the program's sources declare but nothing reached yet may add
            // what the failed ones need (`add_build_string` in a macro).
            if !pass.waiters.entries.is_empty() && self.queue_source_bodies() {
                continue;
            }

            // Only the first is reported; an editor wants the others too.
            let mut failed = std::mem::take(&mut pass.final_failures);

            failed.extend(
                pass.waiters
                    .entries
                    .drain(..)
                    .map(|waiting| (waiting.id, waiting.error)),
            );
            self.ed.errors(failed.iter().map(|(id, e)| (*id, &**e)));

            return Err(failed.into_iter().next().unwrap().1);
        }
    }

    /// Lower the queued bodies that can be lowered now, for compile-time code running in the
    /// middle of checking. A body may need something still being computed (the layout of the
    /// struct whose constant is being evaluated); it stays queued, so the final `drain_bodies`
    /// reports its error. Returns the first such error.
    pub fn drain_bodies_lenient(&mut self) -> Option<Box<Diagnostic>> {
        self.drain_lenient(false)
    }

    /// `drain_bodies_lenient` for callers that have no use for the error: a body that cannot be
    /// lowered yet stays queued, and the final drain reports it.
    pub fn lower_ready_bodies(&mut self) {
        self.drain_lenient(false);
    }

    /// `lower_ready_bodies` that stops only between bodies (see `drain_lenient`).
    fn lower_ready_bodies_between(&mut self) {
        self.drain_lenient(true);
    }

    /// `drain_bodies_lenient`; `between` notices a stop only between bodies, never inside one,
    /// and leaves the bodies it did not reach queued.
    fn drain_lenient(&mut self, between: bool) -> Option<Box<Diagnostic>> {
        self.pr.waiting_depth += 1;

        let first = self.drain_lenient_waiting(between);

        self.pr.waiting_depth -= 1;

        if self.pr.waiting_depth == 0 {
            self.pr.declared_log.clear();
            self.pr.missed_names.clear();
        }

        first
    }

    fn drain_lenient_waiting(&mut self, between: bool) -> Option<Box<Diagnostic>> {
        let mut first: Option<Box<Diagnostic>>;
        let mut retry = Vec::new();
        // Failed after their compile-time code ran: not tried again within this call.
        let mut finished = Vec::new();
        let mut finished_error = None;

        if self.lower_epoch() != self.pr.parked_epoch
            || self
                .pr
                .parked_bodies
                .iter()
                .any(|&id| !self.failure_reusable(id, self.pr.parked_epoch))
        {
            self.pr.unpark_bodies();
        }

        // A body that fails waits for what it needs, as in `drain_bodies`: one lowered later may
        // declare it (`#insert,scope(...)` into a file).
        let mut waiters = Waiters::default();

        loop {
            first = None;

            while let Some(id) = self.pr.body_queue.pop() {
                if between && crate::interrupt::should_stop() {
                    self.pr.body_queue.push(id);
                    break;
                }

                if self.proc(id).body_state != BodyState::Queued {
                    continue;
                }

                // A body that failed is only worth another attempt once something it could be
                // waiting for happened (code added, a compile-time run finished). Otherwise every
                // compile-time call redoes the failing work, which compounds when that work itself
                // runs compile-time code (a body using a module that did not load). Such bodies are
                // parked, so later calls in the same epoch skip them without looking.
                let epoch = self.lower_epoch();

                if let Some((at, err)) = self.pr.lenient_failures.get(&id)
                    && *at == epoch
                    && self.failure_reusable(id, epoch)
                {
                    first.get_or_insert_with(|| err.clone());

                    if epoch != self.pr.parked_epoch {
                        retry.append(&mut self.pr.parked_bodies);
                        self.pr.parked_epoch = epoch;
                    }

                    self.pr.parked_bodies.push(id);

                    continue;
                }

                let misses = (
                    self.epochs.placeholder_misses,
                    self.epochs.in_progress_misses,
                );
                let traps = self.ct.traps;
                let missed = self.pr.missed_names.len();

                let lowered = if between {
                    crate::interrupt::shielded(|| self.lower_body(id))
                } else {
                    self.lower_body(id)
                };

                match lowered {
                    Ok(()) => {
                        self.ide_failure_changed(id);
                        self.pr.lenient_failures.remove(&id);
                    }
                    Err(e) => {
                        // Waiting for a `#placeholder` is settled by the metaprogram, at any time;
                        // something in progress (a signature, a layout) by the caller finishing.
                        if (
                            self.epochs.placeholder_misses,
                            self.epochs.in_progress_misses,
                        ) == misses
                        {
                            let epoch = self.lower_epoch();

                            self.pr.lenient_failures.insert(id, (epoch, e.clone()));
                        }

                        if self.ct.traps != traps {
                            // Running it again would repeat compile-time code on top of what the
                            // failed run left behind: not within this call, and in a later one
                            // only once something changed (the failure above is reused until then).
                            finished_error.get_or_insert(e);
                            finished.push(id);

                            continue;
                        }

                        first.get_or_insert_with(|| e.clone());
                        waiters.entries.push(self.waiting_for(id, e, missed));
                    }
                }

                self.pr.missed_names.truncate(missed);
            }

            let woken = waiters.wake(self);

            if woken.is_empty() || (between && crate::interrupt::fired()) {
                break;
            }

            // A stop between bodies leaves some untried, with the facts of their last attempt.
            if !between {
                self.ide_take_back_failed_bodies(&woken);
            }

            self.pr.body_queue.extend(woken.into_iter().rev());
        }

        self.pr.body_queue.extend(retry);
        self.pr
            .body_queue
            .extend(waiters.entries.iter().map(|waiting| waiting.id));
        self.pr.body_queue.extend(finished);
        first = first.or(finished_error);

        if first.is_none()
            && let Some(id) = self.pr.parked_bodies.last()
            && let Some((_, err)) = self.pr.lenient_failures.get(id)
        {
            first = Some(err.clone());
        }

        first
    }

    /// How long a failed layout of struct `s` stays failed. The editor keeps every failure as long
    /// as `lower_epoch` holds. A compile keeps a failure on a name nothing declares until a file,
    /// module or run is added or a declaration appears where the struct finds names. A struct
    /// written in module and file scopes finds them by walking out through those, so only
    /// `declaration_generation` counts (a struct being instantiated moves `namespace_generation`,
    /// not this). A struct inside a procedure, a block or another struct can also find a name
    /// in those scopes, so any change of the namespace counts.
    pub(in crate::sema) fn layout_failure_epoch(&self, s: StructId) -> u64 {
        if self.ed.counts_scope_changes() {
            return self.lower_epoch();
        }

        let base = self.loaded_sources() + self.ct.runs_done;
        let generation = if self.struct_outside_local_scopes(s) {
            self.epochs.declaration_generation
        } else {
            self.epochs.namespace_generation
        };

        base as u64 + self.src.sources.len() as u64 + generation
    }

    /// Whether every scope around struct `s`'s own is a module, file or root scope.
    fn struct_outside_local_scopes(&self, s: StructId) -> bool {
        let Some(src) = self.ty.struct_asts.get(&s) else {
            return false;
        };
        let mut scope = self.scope(src.scope).parent;

        while let Some(id) = scope {
            let at = self.scope(id);

            if !matches!(
                at.kind,
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root
            ) || at.inserted_into.is_some()
                || !at.fallbacks.is_empty()
            {
                return false;
            }

            scope = at.parent;
        }

        true
    }

    /// Counts the sources, files and modules loaded so far, whatever loaded them.
    fn loaded_sources(&self) -> usize {
        self.src.added + self.src.files.len() + self.ns.modules.len()
    }

    /// Counts the sources, files, modules and compile-time runs that came since a compile
    /// began: what a waiting body is woken by whatever it waits for. A module of the library that
    /// a lookup loads is not counted: what waits looked there too. A change to a scope is
    /// not counted here: `declared_log` says which name it declared, and a body waits for that
    /// (`Waiters::wake`), where counting it would wake every waiting body after each struct
    /// that is instantiated.
    fn source_epoch(&self) -> u64 {
        let loaded = self.loaded_sources() - self.src.outlines.loaded_on_use();

        (loaded + self.ct.runs_done) as u64
    }

    /// Counts the events after which a body that failed to lower may succeed.
    pub(crate) fn lower_epoch(&self) -> u64 {
        let base = self.source_epoch();
        // Generated declarations/using entries can become visible without loading
        // a file or completing another run. IDE failure reuse must observe that
        // progress too. Body-local scopes are recreated by each lowering attempt, and the
        // parameter scope of a struct instance by each use of it; their bindings cannot repair
        // another procedure and are not progress.
        let namespaces = if self.ed.counts_scope_changes() {
            #[cfg(debug_assertions)]
            self.check_namespace_generation();
            self.src.sources.len() as u64 + self.epochs.namespace_generation
        } else {
            0
        };

        base + namespaces
    }

    /// Every change to what the scopes hold must move `namespace_generation`.
    #[cfg(debug_assertions)]
    fn check_namespace_generation(&self) {
        // Counting every scope costs as much as the compile of a small program, and the epoch
        // is read once per queued body: the first calls are all checked, later ones every 64th.
        let (last_total, last_generation, calls) = self.namespace_check.get();
        let calls = calls.saturating_add(1);

        if calls > 256 && calls % 64 != 0 {
            self.namespace_check
                .set((last_total, last_generation, calls));
            return;
        }

        let total = self
            .ns
            .scopes
            .iter()
            .enumerate()
            // The scopes `namespace_changed` does not count (see there).
            .filter(|(_, scope)| {
                !matches!(
                    scope.kind,
                    ScopeKind::Proc | ScopeKind::Block | ScopeKind::Macro | ScopeKind::StructParams
                )
            })
            .map(|(index, scope)| {
                self.scope_all_names(crate::sema::ScopeId(index as u32))
                    .values()
                    .map(|ids| ids.len())
                    .sum::<usize>()
                    + scope.imports.len()
                    + scope.usings.len()
                    + scope.pending_done
            })
            .sum::<usize>();

        debug_assert!(
            total == last_total || self.epochs.namespace_generation != last_generation,
            "a scope changed without `namespace_changed`"
        );
        self.namespace_check
            .set((total, self.epochs.namespace_generation, calls));
    }

    /// The procedures whose target is IR function `func`, lowest id first.
    pub(in crate::sema) fn procs_of_func(
        &self,
        func: ir::FuncId,
    ) -> impl Iterator<Item = ProcId> + '_ {
        self.pr
            .func_targets
            .get(&func)
            .into_iter()
            .flatten()
            .copied()
            .filter(
                move |&id| matches!(self.proc(id).target, Some(ProcTarget::Func(f)) if f == func),
            )
    }

    /// The procedure behind IR function `func` if its body is queued (not lowered yet).
    pub fn queued_proc_of(&self, func: ir::FuncId) -> Option<ProcId> {
        self.procs_of_func(func)
            .find(|&id| self.proc(id).needs_body())
    }

    /// Whether the body of `id` is left unchecked (`Options::defer_library_bodies`).
    pub(in crate::sema) fn defers_body(&self, id: ProcId) -> bool {
        self.options.defer_library_bodies() && self.library_body(id)
    }

    /// Whether `id` is a library procedure that is not generic, not a macro and not made for a
    /// call (an instance is checked where it was asked for): its body is checked only when
    /// something uses it, and may be left unchecked until then (`defers_body`).
    pub(crate) fn library_body(&self, id: ProcId) -> bool {
        let p = self.proc(id);

        !p.is_poly && !p.is_macro && p.bindings.is_none() && self.is_library_file(p.span.file)
    }

    /// Check every body left unchecked and what they reach: the lints read the bodies of what
    /// the code they check calls. Failures are the library's, which no answer shows. A stop
    /// takes effect between bodies: what was lowered is kept, and the rest is left queued for
    /// the next call.
    pub fn lower_deferred_bodies(&mut self) {
        if !self.bodies_deferred() {
            return;
        }

        // Lowering only adds to what the editor recorded.
        let index = self.ide_index_mark(None);
        let was = std::mem::replace(&mut self.options.defer_library_bodies, false);
        let pending: Vec<ProcId> = self
            .pr
            .ids()
            .filter(|&id| self.proc(id).body_state == BodyState::Deferred)
            .collect();

        // The bodies that failed before wait in the queue. Nothing a library body declares can
        // help them, and checking one again would record what it declares twice.
        self.pr.unpark_bodies();

        let failures = &self.pr.lenient_failures;
        let failed: Vec<ProcId> = self
            .pr
            .body_queue
            .extract_if(.., |id| failures.contains_key(id))
            .collect();

        for &id in &pending {
            self.pr.procs[id.0 as usize].body_state = BodyState::Queued;
            self.pr.promoted_bodies += 1;
            self.pr.deferred_bodies -= 1;
            crate::progress::procedure_queued();
            self.pr.body_queue.push(id);
        }

        // Their failures are the library's, which no answer shows.
        let unseen = self.caches.unseen.replace(true);

        self.lower_ready_bodies_between();

        self.caches.unseen.set(unseen);

        // Stopped: those it did not try are deferred again.
        if crate::interrupt::fired() {
            let untried: HashSet<ProcId> = pending
                .into_iter()
                .filter(|&id| {
                    self.proc(id).body_state == BodyState::Queued
                        && !self.pr.lenient_failures.contains_key(&id)
                })
                .collect();

            self.pr.body_queue.retain(|id| !untried.contains(id));

            for &id in &untried {
                self.pr.procs[id.0 as usize].body_state = BodyState::Deferred;
                self.pr.promoted_bodies -= 1;
                self.pr.deferred_bodies += 1;
            }
        }

        self.pr.body_queue.extend(failed);
        self.options.defer_library_bodies = was;
        self.ide_index_follow(index, []);
    }

    /// Whether a body is left unchecked (`BodyState::Deferred`): `lower_deferred_bodies` has
    /// work to do.
    pub fn bodies_deferred(&self) -> bool {
        self.pr
            .ids()
            .any(|id| self.proc(id).body_state == BodyState::Deferred)
    }

    /// Lower the queued bodies reachable from IR function `root` (calls, procedure addresses,
    /// procedure pointers in globals), and nothing else. Returns the first error.
    pub fn lower_reachable_from(&mut self, root: ir::FuncId) -> Option<Box<Diagnostic>> {
        self.lower_reachable_roots(vec![root], Vec::new()).0
    }

    /// Lower what `root` reaches so that C may call it, and mark all of it ready: a callback
    /// may run any of those bodies and hand a callback to C from there, where nothing can be
    /// waited for. Returns the first error.
    pub fn lower_callable(&mut self, root: ir::FuncId) -> Option<Box<Diagnostic>> {
        let (first, reached) = self.lower_reachable_roots(vec![root], Vec::new());

        if first.is_none() {
            for f in reached {
                if matches!(self.out.program.funcs.get(f.0 as usize), Some(Some(_))) {
                    self.ct.interp.mark_callable_ready(f);
                }
            }
        }

        first
    }

    fn lower_reachable_roots(
        &mut self,
        mut work: Vec<ir::FuncId>,
        mut global_work: Vec<u32>,
    ) -> (Option<Box<Diagnostic>>, crate::fxhash::HashSet<ir::FuncId>) {
        let mut first = None;
        let (mut funcs, mut globals) = (HashSet::default(), HashSet::default());

        loop {
            while let Some(g) = global_work.pop() {
                if !globals.insert(g) {
                    continue;
                }

                let global: &ir::Global = &self.out.program.globals[g as usize];

                global.each_use(&mut work, &mut global_work);
            }

            let Some(f) = work.pop() else {
                break;
            };

            if !funcs.insert(f) {
                continue;
            }

            if self
                .out
                .program
                .funcs
                .get(f.0 as usize)
                .is_none_or(Option::is_none)
                && let Some(p) = self.queued_proc_of(f)
                && !self.ed.is_signature_only(p)
                && let Err(e) = self.lower_body(p)
            {
                first.get_or_insert(e);
            }

            let Some(Some(func)) = self.out.program.funcs.get(f.0 as usize) else {
                continue;
            };

            func.each_use(&mut work, &mut global_work);
        }

        (first, funcs)
    }

    /// Lower `id` and then the bodies its lowering queued (its callees, transitively), but
    /// nothing queued before. Returns the first error.
    pub fn lower_with_callees(&mut self, id: ProcId) -> Option<Box<Diagnostic>> {
        let mark = self.pr.body_queue.len();

        if let Err(e) = self.lower_body(id) {
            return Some(e);
        }

        let mut first = None;
        let mut failed = Vec::new();

        while self.pr.body_queue.len() > mark {
            let q = self.pr.body_queue.pop().unwrap();

            if self.proc(q).body_state != BodyState::Queued {
                continue;
            }

            if let Err(e) = self.lower_body(q) {
                first.get_or_insert(e);
                failed.push(q);
            }
        }

        self.pr.body_queue.extend(failed);
        first
    }
}

impl ProcState {
    /// The errors of the bodies that failed their last lenient attempt.
    pub(crate) fn lenient_failures_list(&self) -> Vec<Diagnostic> {
        self.lenient_failures
            .values()
            .map(|(_, e)| (**e).clone())
            .collect()
    }

    /// Put the parked bodies back in the queue.
    fn unpark_bodies(&mut self) {
        let parked = std::mem::take(&mut self.parked_bodies);

        self.body_queue.extend(parked);
    }

    /// Takes the bodies out of the queue that a drain left there: each was tried and failed.
    pub(crate) fn take_failed_bodies(&mut self) -> Vec<ProcId> {
        self.unpark_bodies();
        std::mem::take(&mut self.body_queue)
    }

    /// Undoes `set_proc_target(id, ProcTarget::Func(func))`.
    pub(in crate::sema) fn clear_proc_target(&mut self, id: ProcId, func: ir::FuncId) {
        self.procs[id.0 as usize].target = None;

        if let Some(procs) = self.func_targets.get_mut(&func) {
            procs.retain(|&p| p != id);
        }
    }

    pub(in crate::sema) fn set_proc_target(&mut self, id: ProcId, target: ProcTarget) {
        self.procs[id.0 as usize].target = Some(target);

        if let ProcTarget::Func(func) = target {
            let procs = self.func_targets.entry(func).or_default();

            if let Err(at) = procs.binary_search(&id) {
                procs.insert(at, id);
            }
        }
    }
}
