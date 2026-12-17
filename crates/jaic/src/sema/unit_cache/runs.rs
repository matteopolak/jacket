//! The answers of compile-time runs, kept with the library state they were made in, so the same
//! run in a later compile is not run again.
//!
//! A run is answered from memory only when everything it could have depended on is in its key
//! (the code of the thunk, the options, the library state) and everything it did was a
//! computation: it made no output, read no clock, called no foreign procedure outside the pure
//! list, used no compiler operation, wrote no global that outlives a run, and ran no code of
//! the program being compiled. Any doubt is a refusal, and a refusal is remembered.
use std::sync::Arc;

use super::bodies::{Counts, InstArg, SymArg};
use crate::ide::Recorder;
use crate::intern::Sym;
use crate::ir::{self, RelocTarget};
use crate::sema::Span;
use crate::sema::lower::FnCtx;
use crate::sema::{Compiler, TypeId, Value};

/// A value a run gave, as far as one can be kept: the number, truth or text of a constant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredValue {
    Int(i128),
    Bool(bool),
    String(Arc<[u8]>),
    /// An aggregate that points at nothing: its bytes.
    Bytes(Arc<[u8]>),
}

impl StoredValue {
    pub(in crate::sema) fn of_value(value: &Value) -> Option<StoredValue> {
        Some(match value {
            Value::Int(n) => StoredValue::Int(*n),
            Value::Bool(b) => StoredValue::Bool(*b),
            Value::String(s) => StoredValue::String(s.clone()),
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

/// What the cache holds for a run about to start.
pub(in crate::sema) enum RunSlot {
    None,
    /// The run cannot be answered from memory.
    Refused,
    Kept(Arc<Vec<StoredValue>>),
    /// Nothing is held: the run is made, and its answer kept under the key.
    Missing(String, u64),
}

/// What was counted when a run started.
pub(in crate::sema) struct RunMark {
    counts: Counts,
    effects: u64,
    ambient: u64,
    events: u64,
    traps: u64,
    funcs: usize,
    globals: usize,
}

impl Compiler {
    /// Whether a run may be answered from memory here: where running it would be refused or
    /// stopped, it is not answered.
    fn runs_may_be_answered(&mut self, span: Span) -> bool {
        // An editor compile records what each run read and looked up.
        !(self.ed.is_live()
            || self.ed.type_probe
            || self.ed.refuse_untrusted(span)
            || self.ct.interp.host.stop_requested())
    }

    /// Looks for the answer of the run of `f`, which gives values of types `tys`.
    pub(in crate::sema) fn run_slot(&mut self, f: &FnCtx, tys: &[TypeId], span: Span) -> RunSlot {
        if !self.runs_may_be_answered(span) {
            return RunSlot::None;
        }

        let Some(cache) = self.options.unit_cache.clone() else {
            return RunSlot::None;
        };
        let Some(epoch) = self.src.fs.stdlib_epoch() else {
            return RunSlot::None;
        };

        if f.b.func.debug.is_some() {
            return RunSlot::None;
        }

        let types: Vec<String> = tys.iter().map(|&t| self.ty.types.name(t)).collect();
        let key = format!(
            "{}\0{types:?}\0{}",
            self.unit_cache_key("#run", &[]),
            self.stable_listing(&f.b.func)
        );

        match cache.run(&key, epoch) {
            Some(Some(values)) => RunSlot::Kept(values),
            Some(None) => RunSlot::Refused,
            None => {
                self.unit_uses.run_miss += 1;

                RunSlot::Missing(key, epoch)
            }
        }
    }

    /// What the run counts from, with the globals made from `globals` on the run's own.
    pub(in crate::sema) fn run_mark(&self, globals: usize) -> RunMark {
        let interp = &self.ct.interp;

        RunMark {
            counts: self.effect_counts(),
            effects: interp.effects,
            ambient: interp.ambient,
            events: interp.unit_events.noted_so_far(),
            traps: self.ct.traps,
            funcs: self.out.program.funcs.len(),
            globals,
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
        let stored: Option<Vec<StoredValue>> = values.iter().map(StoredValue::of_value).collect();
        let kept = stored
            .filter(|_| self.run_only_computed(mark))
            .map(Arc::new);

        self.unit_uses.run_built += u32::from(kept.is_some());
        cache.put_run(key, epoch, kept);
    }

    /// Notes a finished run in the logs of the bodies being lowered: a run that only computed
    /// its answer is code that ran at compile time, which a stored body leaves out and a replay
    /// need not repeat; any other run did something the logs do not hold. This is the single
    /// point a `#run` of a body is recorded at.
    pub(in crate::sema) fn effects_run_done(&mut self, mark: &RunMark) {
        if self.pr.effects.is_empty() {
            return;
        }

        if self.run_only_computed_in(mark, true) {
            self.effects_modify_run(&mark.counts);
        } else {
            for log in &mut self.pr.effects {
                log.tainted = true;
            }
        }
    }

    pub(in crate::sema) fn run_only_computed(&mut self, mark: &RunMark) -> bool {
        self.run_only_computed_in(mark, false)
    }

    /// [`Self::run_only_computed`]; with `logged`, the libraries, foreign symbols, variables and
    /// constant addresses that bodies lowered for the run made do not count against it, as the
    /// logs of those bodies hold them.
    fn run_only_computed_in(&mut self, mark: &RunMark, logged: bool) -> bool {
        let interp = &self.ct.interp;
        let same = if logged {
            mark.counts.same_but_logged(&self.effect_counts())
        } else {
            mark.counts.same_but_made(&self.effect_counts())
        };

        if interp.effects != mark.effects
            || interp.ambient != mark.ambient
            || interp.unit_events.noted_so_far() != mark.events
            || self.ct.traps != mark.traps
            || !same
        {
            return false;
        }

        self.run_reached_is_ours(mark)
    }

    /// Whether everything the run could have executed is library code or code made for compile
    /// time, and every global it could have touched is read-only, reset after each run or made
    /// by the run itself.
    fn run_reached_is_ours(&mut self, mark: &RunMark) -> bool {
        let mut funcs: Vec<ir::FuncId> = (mark.funcs..self.out.program.funcs.len())
            .map(|i| ir::FuncId(i as u32))
            .collect();
        let mut globals: Vec<ir::GlobalId> = Vec::new();
        let mut seen_funcs = crate::fxhash::HashSet::default();
        let mut seen_globals = crate::fxhash::HashSet::default();

        loop {
            if let Some(f) = funcs.pop() {
                if !seen_funcs.insert(f) {
                    continue;
                }

                let Some(Some(func)) = self.out.program.funcs.get(f.0 as usize) else {
                    continue;
                };
                let (origin, name, mut copy) = (func.origin, func.name.clone(), func.clone());

                if !self.run_func_is_ours(f, origin, &name) {
                    return false;
                }

                let kept = copy.visit_refs(|r| {
                    match r {
                        ir::Ref::Func(x) => funcs.push(*x),
                        ir::Ref::Global(g) => globals.push(*g),
                        ir::Ref::Foreign(_) | ir::Ref::File(_) => {}
                    }

                    true
                });

                if !kept {
                    return false;
                }
            } else if let Some(g) = globals.pop() {
                if !seen_globals.insert(g) {
                    continue;
                }

                let Some(global) = self.out.program.globals.get(g.0 as usize) else {
                    continue;
                };

                // A global the run did not make and a run does not reset keeps what the run
                // wrote to it for the next one.
                if !global.read_only
                    && g.0 < mark.globals as u32
                    && !self.out.program.reset_globals.contains(&g)
                {
                    return false;
                }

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

    fn run_func_is_ours(&mut self, f: ir::FuncId, origin: ir::FuncOrigin, name: &str) -> bool {
        if origin != ir::FuncOrigin::Procedure {
            return true;
        }

        match self.pr.func_procs.get(&f).copied() {
            Some(proc) => {
                let module = self.scope(self.proc(proc).scope).module;

                self.module_unit_key(module).is_some()
            }
            None => name.starts_with("__"),
        }
    }

    /// The listing of `func` with what its numbers stand for in place of them, and no line
    /// markers: two compiles that numbered the program apart list the same code alike.
    fn stable_listing(&self, func: &ir::Func) -> String {
        let program = &self.out.program;
        let mut text = String::new();

        for line in func.listing().lines() {
            if !line.trim_start().starts_with("Loc {") {
                text.push_str(line);
                text.push('\n');
            }
        }

        let text = replace_numbers(&text, "GlobalId(", |n| {
            let g = program.globals.get(n)?;
            let mut out = format!("{}:{}:{}:{:?}", g.name, g.size, g.align, g.init);

            for r in &g.relocs {
                out.push_str(&format!(" +{}@{}=", r.offset, r.addend));

                match r.target {
                    RelocTarget::Func(f) => {
                        out.push_str(&format!("F{:x}", program.func_keys.get(f.0 as usize)?));
                    }
                    RelocTarget::Global(x) => {
                        let target = program.globals.get(x.0 as usize)?;

                        out.push_str(&format!("G{}:{}", target.name, target.size));
                    }
                    RelocTarget::Foreign(x) => {
                        out.push_str(&program.foreigns.get(x.0 as usize)?.symbol);
                    }
                }
            }

            Some(out)
        });
        let text = replace_numbers(&text, "FuncId(", |n| {
            Some(format!("{:x}", program.func_keys.get(n)?))
        });

        replace_numbers(&text, "ForeignId(", |n| {
            Some(program.foreigns.get(n)?.symbol.clone())
        })
    }
}

/// `text` with each `mark` followed by a number written as what `name` says that number stands for.
fn replace_numbers(text: &str, mark: &str, name: impl Fn(usize) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(at) = rest.find(mark) {
        let (before, after) = rest.split_at(at + mark.len());
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();

        out.push_str(before);

        match after[..digits].parse::<usize>().ok().and_then(&name) {
            Some(named) => out.push_str(&named),
            None => out.push_str(&after[..digits]),
        }

        rest = &after[digits..];
    }

    out.push_str(rest);
    out
}

/// What a `#modify` block gave: the final values of its variables, or why it rejected them.
#[derive(Clone, Debug, PartialEq, Eq)]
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

const REJECTED: &str = "#modify rejected the arguments to ";

impl Compiler {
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
        let Some(epoch) = self.src.fs.stdlib_epoch() else {
            return ModifySlot::None;
        };
        // Only a block of the library: one of the program is not tied to a library state.
        let Some(file) = self.src.sources.try_get(block_span.file) else {
            return ModifySlot::None;
        };
        let path: std::path::PathBuf = file.path.to_path().to_path_buf();
        let Some(root) = self.options.stdlib_root() else {
            return ModifySlot::None;
        };

        if !self.src.canon(&path).starts_with(self.src.canon(root)) {
            return ModifySlot::None;
        }

        let mut seen = Vec::new();

        for (group, list) in [("v", inputs), ("c", constants)] {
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

        let key = format!(
            "{}\0{}\0{}\0{}\0{what}\0{seen:?}",
            self.unit_cache_key("#modify", &[]),
            path.display(),
            block_span.start,
            block_span.end
        );

        match cache.modify(&key, epoch) {
            Some(Some(answer)) => ModifySlot::Kept(answer),
            Some(None) => ModifySlot::Refused,
            None => ModifySlot::Missing(key, epoch),
        }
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
    fn modify_answer(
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
        what: &str,
        result: &crate::sema::Result<Vec<(Sym, Value, TypeId)>>,
    ) {
        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };
        let answer = self.modify_answer(result, what);

        match slot {
            ModifySlot::Missing(key, epoch) => {
                let kept = answer
                    .filter(|_| self.run_only_computed(mark))
                    .map(Arc::new);

                self.unit_uses.run_built += u32::from(kept.is_some());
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
