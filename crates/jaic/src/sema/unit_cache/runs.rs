//! The answers of compile-time runs, kept with the library state they were made in, so the same
//! run in a later compile is not run again.
//!
//! A run is answered from memory only when everything it could have depended on is in its key
//! (the code of the thunk, the options, the library state) and everything it did was a
//! computation: it made no output, read no clock, called no foreign procedure outside the pure
//! list, used no compiler operation, left every global as it found it, and ran no code of the
//! program being compiled. It is used only while no global has changed
//! (`compile_time_state_changed`), as the run could read one. Any doubt is a refusal, and a refusal is remembered.
use std::sync::Arc;

use super::bodies::{Counts, InstArg, SymArg};
use crate::fingerprint::Fingerprint;
use crate::ide::Recorder;
use crate::intern::Sym;
use crate::ir::{self, RelocTarget};
use crate::sema::Span;
use crate::sema::lower::FnCtx;
use crate::sema::proc_state::{ModifyKey, ModifyResult};
use crate::sema::scope::{ScopeId, ScopeKind};
use crate::sema::{Compiler, TypeId, Value};

/// A value a run gave, as far as one can be kept: the number, truth or text of a constant.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum StoredValue {
    Int(i128),
    Bool(bool),
    String(Arc<[u8]>),
    /// An aggregate that points at nothing: its bytes.
    Bytes(Arc<[u8]>),
}

impl StoredValue {
    pub(crate) fn of_value(value: &Value) -> Option<StoredValue> {
        Some(match value {
            Value::Int(n) => StoredValue::Int(*n),
            Value::Bool(b) => StoredValue::Bool(*b),
            // A copy: the value is the compile's, what is stored is for later compiles.
            Value::String(s) => StoredValue::String(Arc::from(&s[..])),
            Value::Bytes(a) if a.relocs.is_empty() => StoredValue::Bytes(a.bytes.as_slice().into()),
            _ => return None,
        })
    }

    pub(in crate::sema) fn value(&self) -> Value {
        match self {
            StoredValue::Int(n) => Value::Int(*n),
            StoredValue::Bool(b) => Value::Bool(*b),
            StoredValue::String(s) => Value::String(s.clone()),
            StoredValue::Bytes(b) => Value::Bytes(Arc::new(crate::sema::value::Aggregate {
                bytes: b.to_vec(),
                relocs: Vec::new(),
            })),
        }
    }
}

/// What an editor keeps of a run that started programs, so a check that changed nothing the run
/// could have read does not start them again: the values it gave, a print of the source it could
/// have depended on, and what it did.
#[derive(Debug)]
pub struct RunSnapshot {
    pub depends: u64,
    pub values: Vec<StoredValue>,
    /// The last program it started as a command line, and when (seconds since 1970).
    pub ran: Option<(String, u64)>,
    pub clock_at: Option<u64>,
    /// The call it made that not every machine can, when those are recorded.
    pub unportable: Option<crate::interp::portability::UnportableCall>,
}

/// What the runs of this compile gave that no text of the program or the library says: part of the
/// key of each body looked for after them.
#[derive(Default)]
pub(in crate::sema) struct Outside {
    /// From the library's own runs, which any body can read.
    library: OutsideValues,
    /// From the program's runs, which a body of the library sees only as arguments.
    program: OutsideValues,
}

#[derive(Default)]
struct OutsideValues {
    /// A hash of all the values so far, 0 when there were none.
    print: u128,
    /// One had no form outside the compile: no body can be looked for or kept any more.
    unknown: bool,
}

impl Outside {
    fn add(&mut self, library: bool, value: Option<u128>) {
        let values = if library {
            &mut self.library
        } else {
            &mut self.program
        };

        match value {
            Some(value) => {
                let mut print = Fingerprint::new("values from outside");

                std::hash::Hasher::write_u128(&mut print, values.print);
                std::hash::Hasher::write_u128(&mut print, value);
                values.print = print.finish128();
            }
            None => values.unknown = true,
        }
    }

    /// What a body of the library, or of the `program`, has in its key.
    pub(in crate::sema) fn key(&self, program: bool) -> Option<(u128, u128)> {
        let unknown = self.library.unknown || program && self.program.unknown;

        (!unknown).then_some((
            self.library.print,
            if program {
                self.program.print
            } else {
                0
            },
        ))
    }
}

/// What the cache holds for a run about to start.
pub(in crate::sema) enum RunSlot {
    None,
    /// The run cannot be answered from memory.
    Refused,
    Kept(Arc<Vec<StoredValue>>),
    /// Nothing is held: the run is made, and its answer kept under the key.
    Missing(String, u64),
}

/// The functions and globals whose code, with all it reaches, an answer can be kept for.
#[derive(Default)]
pub(in crate::sema) struct Cleared {
    funcs: crate::fxhash::HashSet<ir::FuncId>,
    /// How many pointers each global held: one that gains some has to be looked at again.
    globals: crate::fxhash::HashMap<ir::GlobalId, usize>,
    /// Those of `funcs` that had no code yet when they were looked at.
    missing: crate::fxhash::HashSet<ir::FuncId>,
}

/// Whose code a run may have executed for its answer to be used again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// Any: the answer is used only in this compile.
    Any,
    /// Code whose text the answer is found by: the library's, and with `program` the program's.
    Known {
        program: bool,
    },
}

/// What was counted when a run started.
pub(in crate::sema) struct RunMark {
    counts: Counts,
    effects: u64,
    ambient: u64,
    events: u64,
    traps: u64,
    funcs: usize,
    /// Whether earlier code had changed a global.
    changed: bool,
    /// The type descriptors that were not finished.
    unfinished: Vec<ir::GlobalId>,
}

impl Compiler {
    /// Whether a run may be answered from memory here: where running it would be refused or
    /// stopped, it is not answered.
    fn runs_may_be_answered(&mut self, span: Span) -> bool {
        // An editor compile records what each run read and looked up, and so does one that
        // watches the notes the runs read.
        !(self.ed.is_live()
            || self.has_note_marks()
            || self.ed.type_probe
            || self.ed.refuse_untrusted(span)
            || self.ct.interp.host.stop_requested()
            // An answer is made where no global had changed, and holds only there.
            || self.compile_time_state_changed())
    }

    /// Whether compile-time code has left a global (the context, a variable, an array literal)
    /// holding something other than what it starts with: a run made now could read it. Once a
    /// constant was made like that the answer stays yes, as it keeps its value when the global is
    /// put back.
    pub(in crate::sema) fn compile_time_state_changed(&mut self) -> bool {
        // With no cache nothing is kept or answered, so there is nothing to look for.
        if self.options.unit_cache.is_none() || self.ct.constant_from_changed {
            return true;
        }

        self.compile_time_globals_changed()
    }

    /// Whether a global that compile-time code can write holds something other than what it
    /// starts with.
    fn compile_time_globals_changed(&mut self) -> bool {
        // While a run goes on its globals change under the answer.
        let running = self.ct.interp.in_run;

        if let Some((executions, changed)) = self.ct.state_changed
            && !running
            && executions == self.ct.executions
        {
            return changed;
        }

        // A run inside another has the context the outermost one started with.
        let context = self
            .ct
            .context_global
            .filter(|_| self.ct.temporary.running());
        let changed = (context.is_some() && self.ct.temporary.changed)
            || self.ct.interp.state_changed(&self.out.program, context);

        self.ct.state_changed = (!running).then_some((self.ct.executions, changed));
        changed
    }

    /// Looks for the answer of the run of `f`, which gives values of types `tys`.
    pub(in crate::sema) fn run_slot(&mut self, f: &FnCtx, tys: &[TypeId], span: Span) -> RunSlot {
        if !self.runs_may_be_answered(span) {
            return RunSlot::None;
        }

        let Some(cache) = self.options.unit_cache.clone() else {
            return RunSlot::None;
        };
        let Some(epoch) = self.library_epoch() else {
            return RunSlot::None;
        };

        if f.b.func.debug.is_some() {
            return RunSlot::None;
        }

        let types: Vec<String> = tys.iter().map(|&t| self.ty.types.name(t)).collect();
        let key = format!(
            "{}\0{types:?}\0{:032x}",
            self.unit_cache_key("#run", &[]),
            self.run_fingerprint(&f.b.func)
        );

        match cache.run(&key, epoch) {
            Some(Some(values)) => RunSlot::Kept(values),
            Some(None) => RunSlot::Refused,
            None => {
                self.count_use(|u| u.run_miss += 1);

                RunSlot::Missing(key, epoch)
            }
        }
    }

    /// What the run counts from.
    pub(in crate::sema) fn run_mark(&mut self) -> RunMark {
        let changed = self.compile_time_state_changed();

        self.ct.changed_runs += u64::from(changed);
        self.run_mark_given(changed)
    }

    fn run_mark_given(&self, changed: bool) -> RunMark {
        let interp = &self.ct.interp;

        RunMark {
            counts: self.effect_counts(),
            effects: interp.effects,
            ambient: interp.ambient,
            events: interp.unit_events.noted_so_far(),
            traps: self.ct.traps,
            funcs: self.out.program.funcs.len(),
            changed,
            unfinished: self.ty.unfinished_infos(),
        }
    }

    /// Keeps what the run gave under `key` when it only computed it, and notes that it cannot be
    /// kept when it did more.
    pub(in crate::sema) fn run_keep(
        &mut self,
        key: String,
        epoch: u64,
        mark: &RunMark,
        values: &[Value],
    ) {
        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };
        let stored: Option<Vec<StoredValue>> =
            crate::placement::long_lived(|| values.iter().map(StoredValue::of_value).collect());
        let kept = stored
            .filter(|_| self.run_only_computed(mark))
            .map(Arc::new);

        self.count_use(|u| u.run_built += u32::from(kept.is_some()));
        cache.put_run(key, epoch, kept);
    }

    /// Notes a finished run in the logs of the bodies being lowered: a run that only computed
    /// its answer is code that ran at compile time, which a stored body leaves out and a replay
    /// need not repeat; any other run did something the logs do not hold. This is the single
    /// point a `#run` of a body is recorded at.
    ///
    /// What such another run gave (a file's size, what a procedure of the program computes) is in
    /// no text the key of a body has, and reaches bodies that ran nothing themselves, through a
    /// constant, a type or a `#if`. So the values, `values` of the types `tys`, become part of the
    /// key of every body looked for from now on (`Outside`).
    pub(in crate::sema) fn effects_run_done(
        &mut self,
        mark: &RunMark,
        tys: &[TypeId],
        values: &[Value],
        span: Span,
    ) {
        self.effects_answered();

        if self.options.unit_cache.is_none() {
            return;
        }

        if self.run_only_computed_in(mark, true) {
            self.effects_modify_run(&mark.counts);
            return;
        }

        self.effects_taint();

        let library = self.is_library_file(span.file);

        for (&ty, value) in tys.iter().zip(values) {
            let print = self.outside_value(ty, value);

            self.pr.outside.add(library, print);
        }
    }

    /// A print of a value a run gave, or `None` for one that has no form outside this compile.
    fn outside_value(&mut self, ty: TypeId, value: &Value) -> Option<u128> {
        let mut print = Fingerprint::new("value from outside");

        std::hash::Hasher::write(&mut print, &jaic_codec::to_bytes(&self.sym_type(ty)?));

        match value {
            Value::Float(n) => {
                std::hash::Hash::hash(&(0_u8, n.value().to_bits(), n.readings()), &mut print);
            }
            Value::Null | Value::Void => std::hash::Hash::hash(&1_u8, &mut print),
            Value::Bytes(a) => {
                std::hash::Hash::hash(&(2_u8, &a.bytes), &mut print);
                relocs_fingerprint(
                    &self.out.program,
                    &a.relocs,
                    &mut Seen::default(),
                    &mut print,
                )?;
            }
            Value::Proc(proc) => {
                let proc = self.body_proc_ref(*proc)?;

                std::hash::Hasher::write(&mut print, &jaic_codec::to_bytes(&*proc));
            }
            value => {
                let value = self.sym_arg(value)?;

                std::hash::Hasher::write(&mut print, &jaic_codec::to_bytes(&value));
            }
        }

        Some(print.finish128())
    }

    pub(in crate::sema) fn run_only_computed(&mut self, mark: &RunMark) -> bool {
        self.run_only_computed_in(mark, false)
    }

    /// [`Self::run_only_computed`]; with `logged`, the libraries, foreign symbols, variables and
    /// constant addresses that bodies lowered for the run made do not count against it, as the
    /// logs of those bodies hold them.
    fn run_only_computed_in(&mut self, mark: &RunMark, logged: bool) -> bool {
        self.run_left_nothing(mark, logged)
            && !mark.changed
            && !self.compile_time_state_changed()
            && self.run_reached_is_known(
                mark,
                // A body of the program has the text of every file in its key, where the program
                // runs its own code by what its files show; the answer of a run never has.
                Reach::Known {
                    program: logged && self.pr.program_text_is_key,
                },
            )
    }

    /// Whether the run did nothing that is counted (`logged`: [`Self::run_only_computed_in`]).
    fn run_left_nothing(&self, mark: &RunMark, logged: bool) -> bool {
        let interp = &self.ct.interp;
        let same = if logged {
            mark.counts.same_but_logged(&self.effect_counts())
        } else {
            mark.counts.same_but_made(&self.effect_counts())
        };

        same && interp.effects == mark.effects
            && interp.ambient == mark.ambient
            && interp.unit_events.noted_so_far() == mark.events
            && self.ct.traps == mark.traps
    }

    /// Whether nothing the run could have executed uses the allocator's variables or reads a type
    /// descriptor that is not finished, and all of it is code `reach` allows or made for compile
    /// time.
    fn run_reached_is_known(&mut self, mark: &RunMark, reach: Reach) -> bool {
        let mut cleared = std::mem::take(&mut self.ct.cleared);
        let program = &self.out.program;

        // What is cleared can reach more once a function has got its code or a global a pointer.
        if cleared
            .missing
            .iter()
            .any(|f| matches!(program.funcs.get(f.0 as usize), Some(Some(_))))
            || cleared.globals.iter().any(|(g, &pointers)| {
                program
                    .globals
                    .get(g.0 as usize)
                    .is_none_or(|g| g.relocs.len() != pointers)
            })
        {
            cleared = Cleared::default();
        }

        let mut seen = Cleared::default();
        let known = self.reached_is_known(mark, reach, &cleared, &mut seen);

        if known {
            cleared.funcs.extend(seen.funcs);
            cleared.globals.extend(seen.globals);
            cleared.missing.extend(seen.missing);
        }

        self.ct.cleared = cleared;
        known
    }

    /// [`Self::run_reached_is_known`], which does not look at what is `cleared` again. What it
    /// looked at is added to `seen`.
    fn reached_is_known(
        &mut self,
        mark: &RunMark,
        reach: Reach,
        cleared: &Cleared,
        seen: &mut Cleared,
    ) -> bool {
        let mut funcs: Vec<ir::FuncId> = (mark.funcs..self.out.program.funcs.len())
            .map(|i| ir::FuncId(i as u32))
            .collect();
        let mut globals: Vec<ir::GlobalId> = Vec::new();
        // A description that ended during the run was read before it did.
        let mut unfinished = self.ty.unfinished_infos();

        unfinished.extend(&mark.unfinished);

        loop {
            if let Some(f) = funcs.pop() {
                if cleared.funcs.contains(&f) || !seen.funcs.insert(f) {
                    continue;
                }

                let Some(Some(func)) = self.out.program.funcs.get(f.0 as usize) else {
                    seen.missing.insert(f);
                    continue;
                };
                let (origin, name, file) = (func.origin, func.name.clone(), func.source_file);
                let mut reached: Vec<(ir::RefKind, u32)> = Vec::new();
                let kept = func.each_ref(|kind, n| reached.push((kind, n)));

                if let Reach::Known {
                    program,
                } = reach
                    && !self.run_func_is_ours(f, origin, &name, program)
                {
                    return false;
                }

                // The allocator's variables follow every allocation made before.
                let allocator = self.is_default_allocator_file(crate::source::FileId(file));

                if !allocator
                    && reached.iter().any(|&(kind, n)| {
                        kind == ir::RefKind::Global
                            && self.out.allocator_globals.contains(&ir::GlobalId(n))
                    })
                {
                    return false;
                }

                for (kind, n) in reached {
                    match kind {
                        ir::RefKind::Func => funcs.push(ir::FuncId(n)),
                        ir::RefKind::Global => globals.push(ir::GlobalId(n)),
                        ir::RefKind::Foreign | ir::RefKind::File => {}
                    }
                }

                if !kept {
                    return false;
                }
            } else if let Some(g) = globals.pop() {
                if unfinished.contains(&g) {
                    return false;
                }

                if cleared.globals.contains_key(&g) || seen.globals.contains_key(&g) {
                    continue;
                }

                let Some(global) = self.out.program.globals.get(g.0 as usize) else {
                    continue;
                };

                seen.globals.insert(g, global.relocs.len());

                for reloc in &global.relocs {
                    match reloc.target {
                        RelocTarget::Func(x) => funcs.push(x),
                        RelocTarget::Global(x) => globals.push(x),
                        RelocTarget::Foreign(_) => {}
                    }
                }
            } else {
                return true;
            }
        }
    }

    /// Whether the text of `f` is in what a stored thing is found by: code of the library, or with
    /// `program` also the program's own.
    fn run_func_is_ours(
        &mut self,
        f: ir::FuncId,
        origin: ir::FuncOrigin,
        name: &str,
        program: bool,
    ) -> bool {
        if origin != ir::FuncOrigin::Procedure {
            return true;
        }

        match self.pr.func_procs.get(&f).copied() {
            Some(proc) => {
                let module = self.scope(self.proc(proc).scope).module;
                let of_library = self.ns.main_module != Some(module)
                    && self.is_library_file(self.proc(proc).span.file);

                (of_library || program) && self.module_unit_key(module).is_some()
            }
            None => name.starts_with("__"),
        }
    }

    /// A fingerprint of the code of `func`: its signature, slots and instructions, with what the
    /// numbers of functions, globals and foreign symbols stand for in place of them and no line
    /// markers, so two compiles that numbered the program apart give the same one. The code is
    /// hashed as it is, with no text of it; a global it names is hashed once however often it
    /// is named.
    fn run_fingerprint(&self, func: &ir::Func) -> u128 {
        use std::hash::Hash;

        /// What a number outside the function stands for.
        enum Named {
            Func(u32),
            Global(u32),
            Foreign(u32),
        }

        let program = &self.out.program;
        let mut named: Vec<Named> = Vec::new();
        let mut index: crate::fxhash::HashMap<(ir::RefKind, u32), u32> =
            crate::fxhash::HashMap::default();
        let mut print = Fingerprint::new("run fingerprint");

        func.display_name().hash(&mut print);
        func.sig.params.hash(&mut print);
        func.sig.returns.hash(&mut print);

        for slot in &func.slots {
            (slot.size, slot.align).hash(&mut print);
        }

        func.hash_without_lines(&mut print, |kind, id| {
            let what = match kind {
                ir::RefKind::Func => Named::Func(id),
                ir::RefKind::Global => Named::Global(id),
                ir::RefKind::Foreign => Named::Foreign(id),
                // Only line markers name a file, and they are left out.
                ir::RefKind::File => return id,
            };

            *index.entry((kind, id)).or_insert_with(|| {
                named.push(what);

                named.len() as u32 - 1
            })
        });

        for what in &named {
            match what {
                Named::Func(f) => program.func_keys.get(*f as usize).hash(&mut print),
                Named::Global(g) => global_fingerprint(program, *g as usize).hash(&mut print),
                Named::Foreign(f) => program
                    .foreigns
                    .get(*f as usize)
                    .map(|f| &f.symbol)
                    .hash(&mut print),
            }
        }

        print.finish128()
    }
}

/// What global `n` stands for in a fingerprint: its name and layout, and what its bytes and
/// pointers are.
fn global_fingerprint(program: &ir::Program, n: usize) -> Option<u128> {
    let mut print = Fingerprint::new("run fingerprint");

    hash_global(program, n, &mut Seen::default(), &mut print)?;
    Some(print.finish128())
}

/// The globals hashed so far, each with how many came before it.
type Seen = crate::fxhash::HashMap<usize, usize>;

/// Hashes global `n` and all it points at. One in `seen` is written as its place there: it may
/// point back at itself.
fn hash_global(
    program: &ir::Program,
    n: usize,
    seen: &mut Seen,
    print: &mut Fingerprint,
) -> Option<()> {
    use std::hash::Hash;

    if let Some(at) = seen.get(&n) {
        (0_u8, at).hash(print);
        return Some(());
    }

    let g = program.globals.get(n)?;

    seen.insert(n, seen.len());
    (1_u8, &g.name, g.size, g.align).hash(print);
    g.init.hash(print);
    relocs_fingerprint(program, &g.relocs, seen, print)
}

/// Hashes the pointers `relocs` as what they point at.
fn relocs_fingerprint(
    program: &ir::Program,
    relocs: &[ir::Reloc],
    seen: &mut Seen,
    print: &mut Fingerprint,
) -> Option<()> {
    use std::hash::Hash;

    relocs.len().hash(print);

    for r in relocs {
        (r.offset, r.addend).hash(print);

        match r.target {
            RelocTarget::Func(f) => (0_u8, program.func_keys.get(f.0 as usize)?).hash(print),
            RelocTarget::Global(x) => {
                1_u8.hash(print);
                hash_global(program, x.0 as usize, seen, print)?;
            }
            RelocTarget::Foreign(x) => {
                (2_u8, &program.foreigns.get(x.0 as usize)?.symbol).hash(print);
            }
        }
    }

    Some(())
}

/// What a `#modify` block gave: the final values of its variables, or why it rejected them.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum StoredModify {
    Accepted(Vec<InstArg>),
    /// The text after `#modify rejected the arguments to <what>`.
    Rejected(String),
}

/// What the cache holds for a `#modify` block about to run.
pub(in crate::sema) enum ModifySlot {
    None,
    Refused,
    Kept(Arc<StoredModify>),
    Missing(String, u64),
}

/// A `#modify` block about to run whose answer the compile may keep for itself.
pub(in crate::sema) struct ModifyRun {
    key: ModifyKey,
    generation: u64,
    mark: RunMark,
}

const REJECTED: &str = "#modify rejected the arguments to ";

impl Compiler {
    /// Whether this compile keeps the answers of its own `#modify` blocks. With a unit cache that
    /// one keeps them, the editor records what each run read, and a performance report lists every
    /// run.
    pub(in crate::sema) fn keeps_modify_answers(&self) -> bool {
        self.options.unit_cache.is_none()
            && !self.epochs.checking_is_reported
            && !self.ed.is_live()
            && !self.ed.type_probe
            && !self.has_note_marks()
            && !self.ct.interp.host.stop_requested()
            && !self.ct.twin.recording()
            && self.diag.dependencies.bindings.is_empty()
    }

    /// What a `#modify` block of `scope` is answered for: a name it reads may mean something else
    /// once a scope around it has gained a declaration.
    fn modify_generation(&self, scope: ScopeId) -> u64 {
        let mut at = Some(scope);

        while let Some(scope) = at {
            let s = self.scope(scope);

            if !matches!(
                s.kind,
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root
            ) {
                return self.epochs.namespace_generation;
            }

            at = s.parent;
        }

        self.epochs.declaration_generation
    }

    /// The answer that the same block gave for the same names, when nothing it could have read
    /// has changed.
    pub(in crate::sema) fn modify_answered(
        &mut self,
        key: &ModifyKey,
        span: Span,
    ) -> Option<ModifyResult> {
        let (generation, result) = self.pr.modify_answers.get(key)?;

        if *generation != self.modify_generation(key.1) {
            return None;
        }

        let result = result.clone();

        if self.compile_time_globals_changed() {
            return None;
        }

        self.effects_answered();
        // The rejection names the call that was refused, which is not the one the run was for.
        Some(result.map_err(|mut error| {
            error.span = span;
            error
        }))
    }

    /// What the block named by `key`, about to run, counts from.
    pub(in crate::sema) fn modify_run(&mut self, key: ModifyKey) -> ModifyRun {
        let changed = self.compile_time_globals_changed();

        ModifyRun {
            generation: self.modify_generation(key.1),
            mark: self.run_mark_given(changed),
            key,
        }
    }

    /// Keeps what the block gave when it only computed it.
    pub(in crate::sema) fn modify_ran(&mut self, run: ModifyRun, result: &ModifyResult) {
        let answers = match result {
            Ok(_) => true,
            Err(error) => error.code == crate::diagnostics::Code::ModifyRejectedArguments,
        };

        if answers
            && !run.mark.changed
            && run.generation == self.modify_generation(run.key.1)
            && self.run_left_nothing(&run.mark, false)
            && !self.compile_time_globals_changed()
            && self.run_reached_is_known(&run.mark, Reach::Any)
        {
            self.pr
                .modify_answers
                .insert(run.key, (run.generation, result.clone()));
        }
    }

    /// Looks for the answer of the block at `block_span` given the names it sees.
    pub(in crate::sema) fn modify_slot(
        &mut self,
        block_span: Span,
        what: &str,
        inputs: &[(Sym, Value, TypeId)],
        constants: &[(Sym, Value, TypeId)],
        span: Span,
    ) -> ModifySlot {
        if !self.runs_may_be_answered(span) {
            return ModifySlot::None;
        }

        let Some(cache) = self.options.unit_cache.clone() else {
            return ModifySlot::None;
        };
        let Some(epoch) = self.library_epoch() else {
            return ModifySlot::None;
        };
        // Only a block of the library: one of the program is not tied to a library state.
        let Some(path) = self.library_block_path(block_span.file) else {
            return ModifySlot::None;
        };

        let mut seen = Vec::new();

        for (group, list) in [(0_u8, inputs), (1_u8, constants)] {
            for (name, value, ty) in list {
                let Some(arg) = self.sym_arg(value) else {
                    return ModifySlot::None;
                };
                let Some(ty) = self.sym_type(*ty) else {
                    return ModifySlot::None;
                };

                seen.push((group, name.as_str().to_string(), arg, ty));
            }
        }

        // What the block saw, as a hash of its encoding.
        let mut print = crate::fingerprint::Fingerprint::new("modify arguments");

        std::hash::Hasher::write(&mut print, &jaic_codec::to_bytes(&seen));

        let key = format!(
            "{}\0{path}\0{}\0{}\0{what}\0{:032x}",
            self.unit_cache_key("#modify", &[]),
            block_span.start,
            block_span.end,
            print.finish128()
        );

        match cache.modify(&key, epoch) {
            Some(Some(answer)) => ModifySlot::Kept(answer),
            Some(None) => ModifySlot::Refused,
            None => ModifySlot::Missing(key, epoch),
        }
    }

    /// The path of `file` when it is a file of the library, which is what a `#modify` block of
    /// the library is told by.
    fn library_block_path(&mut self, file: crate::source::FileId) -> Option<Arc<str>> {
        if let Some(known) = self.pr.library_block_paths.get(&file) {
            return known.clone();
        }

        let found = (|| {
            let path = self.src.sources.try_get(file)?.path.to_path().to_path_buf();
            let root = self.options.stdlib_root()?;

            self.src
                .canon(&path)
                .starts_with(self.src.canon(root))
                .then(|| Arc::<str>::from(path.display().to_string()))
        })();

        self.pr.library_block_paths.insert(file, found.clone());
        found
    }

    fn sym_arg(&mut self, value: &Value) -> Option<SymArg> {
        Some(match value {
            Value::Type(t) => SymArg::Type(self.sym_type(*t)?),
            Value::Int(n) => SymArg::Int(*n),
            Value::Bool(b) => SymArg::Bool(*b),
            Value::String(s) => SymArg::String(s.clone()),
            _ => return None,
        })
    }

    /// The answer a kept block stands for in this compile, or `None` when a type it names is not
    /// found (the block is run then).
    pub(in crate::sema) fn modify_replay(
        &mut self,
        answer: &StoredModify,
        what: &str,
        span: Span,
    ) -> Option<crate::sema::Result<Vec<(Sym, Value, TypeId)>>> {
        let args = match answer {
            StoredModify::Rejected(text) => {
                return Some(crate::sema::err(
                    crate::diagnostics::Code::ModifyRejectedArguments,
                    span,
                    format!("{REJECTED}{what}{text}"),
                ));
            }
            StoredModify::Accepted(args) => args,
        };
        let mut out = Vec::new();

        for arg in args {
            let value = match &arg.value {
                SymArg::Type(t) => Value::Type(self.find_type(t)?),
                SymArg::Int(n) => Value::Int(*n),
                SymArg::Bool(b) => Value::Bool(*b),
                SymArg::String(s) => Value::String(s.clone()),
            };

            out.push((Sym::intern(&arg.name), value, self.find_type(&arg.ty)?));
        }

        Some(Ok(out))
    }

    /// What `result` is as an answer to keep, when it can be.
    pub(super) fn modify_answer(
        &mut self,
        result: &crate::sema::Result<Vec<(Sym, Value, TypeId)>>,
        what: &str,
    ) -> Option<StoredModify> {
        match result {
            Ok(values) => {
                let mut args = Vec::new();

                for (name, value, ty) in values {
                    args.push(InstArg {
                        name: name.as_str().to_string(),
                        value: self.sym_arg(value)?,
                        ty: self.sym_type(*ty)?,
                    });
                }

                Some(StoredModify::Accepted(args))
            }
            Err(d) if d.code == crate::diagnostics::Code::ModifyRejectedArguments => d
                .message
                .strip_prefix(&format!("{REJECTED}{what}"))
                .map(|text| StoredModify::Rejected(text.to_string())),
            Err(_) => None,
        }
    }

    /// Keeps what the block gave, or notes that it cannot be kept.
    pub(in crate::sema) fn modify_keep(
        &mut self,
        slot: ModifySlot,
        mark: &RunMark,
        block: crate::source::FileId,
        what: &str,
        result: &crate::sema::Result<Vec<(Sym, Value, TypeId)>>,
    ) {
        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };
        let answer = crate::placement::long_lived(|| self.modify_answer(result, what));
        let beyond = self
            .src
            .files
            .iter()
            .find(|f| f.id == block)
            .is_none_or(|f| self.pr.beyond_library.contains(&f.module));

        match slot {
            ModifySlot::Missing(key, epoch) => {
                let kept = answer
                    .filter(|_| self.run_only_computed(mark) && !beyond)
                    .map(Arc::new);

                self.count_use(|u| u.run_built += u32::from(kept.is_some()));
                cache.put_modify(key, epoch, kept);
            }
            ModifySlot::Kept(kept) => {
                assert_eq!(
                    answer.as_ref(),
                    Some(&*kept),
                    "the stored answer of a #modify block is not the one running it gives"
                );
            }
            ModifySlot::None | ModifySlot::Refused => {}
        }
    }
}
