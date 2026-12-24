//! Compile-time execution: `#run`, constant thunks, global initializers,
//! `#insert`, and reading interpreter memory back into constant values.
use super::lower::{FnCtx, Operand, Origin};
use super::value::Aggregate;
use super::{
    Arc, Compiler, Diagnostic, FileId, ModuleId, Result, ScopeId, SourcePath, Span, Sym, TypeId,
    Value, ast, err, ir, scope, structs, value,
};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::ir::Ty;
use crate::lang_items;
use crate::sema::CompileTime;
use crate::sema::SourceState;
use crate::sema::unit_cache::{RunSlot, StoredValue, Taken, TakenRun};
use crate::types::TypeKind;

impl Compiler {
    /// A fresh compile-time function context. Thunks take the context pointer.
    pub fn thunk_ctx(&self, origin: ir::FuncOrigin, file: FileId) -> FnCtx {
        Self::prepared_thunk(
            FnCtx::new(String::new(), Self::thunk_sig(), file),
            origin,
            file,
        )
    }

    /// `thunk_ctx`, made from the lists of the last context given back with [`Self::give_back_thunk`]
    /// when there is one. Most constants fold without running, so one context serves them all.
    pub(in crate::sema) fn thunk_ctx_reusing(
        &mut self,
        origin: ir::FuncOrigin,
        file: FileId,
    ) -> FnCtx {
        match self.pr.spare_thunk.take() {
            Some(spare) => Self::prepared_thunk(
                FnCtx::recycled(spare, String::new(), Self::thunk_sig(), file),
                origin,
                file,
            ),
            None => self.thunk_ctx(origin, file),
        }
    }

    /// A thunk context that did not run, to be reused by the next `thunk_ctx_reusing`.
    pub(in crate::sema) fn give_back_thunk(&mut self, f: FnCtx) {
        self.pr.spare_thunk = Some(f);
    }

    fn thunk_sig() -> ir::Sig {
        ir::Sig {
            params: vec![Ty::Ptr],
            returns: vec![],
            conv: ir::Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        }
    }

    fn prepared_thunk(mut f: FnCtx, origin: ir::FuncOrigin, file: FileId) -> FnCtx {
        // Named only once it runs (`call_thunk`): most fold to a constant and never do.
        f.b.func.origin = origin;
        f.compile_time = true;

        // A debugger shows the code of a `#run` like any procedure's: it names the thunk's
        // frame and gets the variables the block declares.
        if crate::debugger::attached().is_some() {
            f.b.func.debug = Some(Box::new(ir::FuncDebug {
                name: origin.thunk_name().to_string(),
                file: file.0,
                line: 0,
                result: None,
                scopes: vec![ir::DebugScope {
                    parent: 0,
                    line: 0,
                    col: 0,
                }],
                vars: Vec::new(),
            }));
        }

        f.take_context_param(f.b.param(0));
        f
    }

    /// A procedure-level child of `scope` so compile-time code cannot see runtime locals.
    pub fn thunk_scope(&mut self, scope: ScopeId) -> ScopeId {
        if let Some(&s) = self.ns.thunk_scopes.get(&scope) {
            return s;
        }

        let module = self.scope(scope).module;
        let s = self.new_scope(scope::ScopeKind::Proc, Some(scope), module, None);

        self.ns.thunk_scopes.insert(scope, s);

        s
    }

    /// Finish thunk `f` that computes `op`, run it, and read the result back as a constant.
    pub fn run_thunk(&mut self, f: FnCtx, op: Operand, span: Span) -> Result<Operand> {
        let first = self.run_thunk_all(f, op, span)?.into_iter().next();
        Ok(first.unwrap_or(Operand::Void))
    }

    /// `run_thunk` keeping every value of a multi-value result (`a, b :: #run f();`).
    pub fn run_thunk_all(&mut self, mut f: FnCtx, op: Operand, span: Span) -> Result<Vec<Operand>> {
        self.ide_require_parsed_body(span)?;
        let op = self.settle_untyped(op, None);
        let values = match op {
            Operand::Void => Vec::new(),
            Operand::Multi(values) => values,
            other => {
                let ty = other.ty();

                if ty == TypeId::VOID {
                    Vec::new()
                } else {
                    vec![other]
                }
            }
        };
        let mut out = Vec::new();

        for operand in values {
            let parameters = self.callable_operand_parameters(&operand)?;
            let (ty, v) = self.rvalue(&mut f, operand, span)?;
            let size = self.size_of(ty, span)?;
            let align = self.align_of(ty, span)?;

            // Another run can use the result.
            self.note_opened(ty);

            let g = self.out.program.add_scratch_global(ir::Global {
                name: "run.result".into(),
                size: size.max(1),
                align,
                init: Vec::new(),
                relocs: Vec::new(),
                read_only: false,
                export: None,
                section: None,
            });
            let addr = f.b.global_addr(g);

            self.store_value(&mut f, ty, addr, v, span)?;
            out.push((ty, g, parameters));
        }

        f.b.ret(Vec::new());

        let tys: Vec<TypeId> = out.iter().map(|(ty, ..)| *ty).collect();
        let slot = self.run_slot(&f, &tys, span);
        let mark = self.run_mark();
        let verify = self.options.verify_stored_bodies;
        let mut values = Vec::new();

        let snapshot = self.ide_run_snapshot(span, out.len());

        if let Some(snapshot) = snapshot {
            values.extend(snapshot.values.iter().map(StoredValue::value));
        } else if let (RunSlot::Kept(kept), false) = (&slot, verify) {
            self.count_use(|u| u.run_hit += 1);
            self.effects_answered();
            values.extend(kept.iter().map(StoredValue::value));
            self.note_taken(Taken::Run(Box::new(TakenRun {
                thunk: f,
                results: out.iter().map(|&(ty, g, _)| (ty, g)).collect(),
                answer: Arc::clone(kept),
                span,
            })));
        } else {
            let host_before = self.ct.interp.host.effects();
            let printed_at = self.ide_output_mark();

            self.call_thunk(f, span)?;

            for &(ty, g, _) in &out {
                let addr = self
                    .ct
                    .interp
                    .global_addr(&self.out.program, g)
                    .map_err(|t| {
                        Box::new(Diagnostic::new(Code::RuntimeTrap, span, t.into_message()))
                    })?;

                values.push(self.read_value(addr, ty, span)?);
            }

            self.effects_run_done(&mark);
            self.ide_keep_snapshot(span, &values, host_before, printed_at);

            match slot {
                RunSlot::Kept(kept) => {
                    let again: Vec<StoredValue> =
                        values.iter().filter_map(StoredValue::of_value).collect();

                    assert_eq!(
                        again, *kept,
                        "the stored answer of a run is not the one running it gives"
                    );
                }
                RunSlot::Missing(key, epoch) => self.run_keep(key, epoch, &mark, &values),
                RunSlot::None | RunSlot::Refused => {}
            }
        }

        let mut results = Vec::new();

        for ((ty, _, parameters), value) in out.into_iter().zip(values) {
            results.push(
                (match value {
                    Value::Type(t) => Operand::Type(t),
                    value => {
                        // An integer computed by running code is an integer constant like a
                        // literal: it takes the type of the operand or target it meets. Unlike a
                        // literal it has a type of its own, which a literal meeting it takes.
                        let untyped = matches!(value, Value::Int(_))
                            && matches!(self.ty.types.kind(ty), TypeKind::Int { .. });

                        Operand::Const {
                            ty,
                            value,
                            untyped,
                            origin: if untyped {
                                Origin::Run
                            } else {
                                Origin::Computed
                            },
                        }
                    }
                })
                .with_callable(parameters),
            );
        }

        Ok(results)
    }

    /// How the compile-time code at `span` is named to someone watching the build: the start
    /// of its expression and where it is, `#run build() (first.jai:18)`.
    pub(in crate::sema) fn run_label(&self, span: Span) -> String {
        let file = self.src.sources.get(span.file);
        let (line, _) = file.line_col(span.start);
        let text = file
            .text
            .get(span.start as usize..(span.end as usize).min(file.text.len()))
            .unwrap_or_default();
        let head = text.split(['{', '\n']).next().unwrap_or_default().trim();
        let head: String = head.chars().take(40).collect();
        let name = file.path.to_path().file_name().map_or_else(
            || "<generated>".into(),
            |n| n.to_string_lossy().into_owned(),
        );

        if head.starts_with("#run") {
            format!("{head} ({name}:{line})")
        } else {
            format!("#run {head} ({name}:{line})")
        }
    }

    /// Finish the compile-time function `f` and run it; returns its scalar results. A run that
    /// started and ended in an error is noted for the editor (`ide_run_failed`): what it would
    /// have run after is not known. Not one that never started (it did not check, or the
    /// workspace is untrusted), nor one a finished compile refused.
    pub fn call_thunk(&mut self, f: FnCtx, span: Span) -> Result<Vec<u64>> {
        let probe = self.ed.type_probe;
        let started = self.ct.executions;
        let outside = self.ct.interp.host.effects();
        let mut result = self.call_thunk_body(f, span);

        // A sketch's run that wanted a program or the environment got neither: unknown result.
        let now = self.ct.interp.host.effects();

        if self.ct.sketched.is_some()
            && (now.process, now.environment) != (outside.process, outside.environment)
        {
            let why = "compile-time code of a sketch reaches nothing outside";

            result = err(Code::Untrusted, span, why);
        }

        if let Err(e) = &result
            && !probe
            && self.ct.executions != started
            && e.code != Code::Untrusted
            && e.code != Code::CompileClosed
        {
            self.ide_note_run_failed();
        }

        result
    }

    /// In an untrusted workspace, has the interpreter stop at any procedure that is not in a
    /// library file: library code that runs may be handed a workspace procedure.
    fn refuse_workspace_files(&mut self) {
        if !self.ed.is_untrusted() {
            return;
        }

        let refused = (0..self.src.sources.len())
            .map(|file| !self.is_library_file(FileId(file as u32)))
            .collect();

        self.ct.interp.refuse_files(refused);
    }

    fn call_thunk_body(&mut self, f: FnCtx, span: Span) -> Result<Vec<u64>> {
        if self.ed.type_probe {
            return err(
                Code::ContextualTypeInference,
                span,
                "contextual type inference requires compile-time execution",
            );
        }

        // The one place compile-time code starts running (`#run`, computed `#insert`,
        // `#modify`, build metaprograms): an untrusted workspace's code never does. The
        // standard library is not the workspace's code: its `#run`s (a `Vec`'s alignment) run,
        // and reaching a workspace procedure from one stops the interpreter there
        // (`Interp::refuse_files`).
        if !self.is_library_file(span.file) && self.ed.refuse_untrusted(span) {
            return Err(Box::new(Diagnostic::new(
                Code::Untrusted,
                span,
                "compile-time code is not run in an untrusted workspace",
            )));
        }

        // Code reading what a sketch made up would run with values no build gives it.
        if self.reads_stand_ins(span) {
            let why = "compile-time code is not run on a sketch's stand-in values";
            return err(Code::Untrusted, span, why);
        }

        if self.ct.interp.host.stop_requested() {
            return Err(Box::new(super::trap_report::stopped(span)));
        }

        self.refuse_workspace_files();

        let _observed = crate::progress::run_started(|| self.run_label(span));
        let mut func = f.b.finish();

        if let Some(debug) = func.debug.as_mut() {
            let (line, _) = self.src.sources.get(span.file).line_col(span.start);

            debug.file = span.file.0;
            debug.line = line;
        }

        if func.name.is_empty() {
            func.name = func.origin.thunk_name().into();
        }

        if let Err(error) = self.preflight_thunk_entry(&func) {
            // The code the run starts with did not check: it never started, and an edit of that
            // code may let it. A run a finished compile refused, or an untrusted workspace's, is
            // not a failure of the code (`call_thunk`).
            if error.code != Code::Untrusted && error.code != Code::CompileClosed {
                self.ide_note_run_failed();
            }

            return Err(error);
        }

        self.note_run_started(span);
        self.settle_record_reads();

        let key = self.span_key(&func.name, span);
        let id = self.out.program.reserve_func(func.name.clone(), key);

        self.out.program.funcs[id.0 as usize] = Some(func);
        // The entry thunk is ready. Callee bodies are compiled when execution
        // actually requests them; taking a procedure value does not need a body.
        let mut deferred = None;
        let ctx = self.compile_time_context(span)?;

        // The trace layout needs the Context type. When it could not be laid out yet (its
        // declarations wait on an import that fails), asking again would expand every pending
        // item once more, re-entrantly and for each thunk below it: exponential in their depth.
        if self.ty.context_type.is_some() {
            self.enable_stack_traces(span);
        }

        self.ct.interp.compile_time = true;
        let real = self.meta.twin || self.ct.host_runs.contains(&span);
        let described = if real {
            None
        } else {
            self.described_processor()
        };
        let outer_described = std::mem::replace(&mut self.ct.interp.described, described);
        // A run inside another notes its own events: the outer run's belong to its module.
        let outer_unit_events = self.ct.interp.unit_events.enter();
        let options_frame = crate::sema::options_access::Frame::enter();

        self.ide_watch_notes();
        let effects = self.ct.interp.effects;
        let outer = self.ct.interp.run_effects.replace(effects);
        // Typed exports belong to this run (a nested one keeps the outer run's aside).
        let outer_exports = (
            std::mem::take(&mut self.ct.interp.code_exports),
            std::mem::take(&mut self.ct.interp.code_export_cursor),
            std::mem::take(&mut self.ct.interp.run_codes),
        );
        let callee = self.out.program.funcs[id.0 as usize]
            .as_ref()
            .and_then(super::super::ir::Func::first_direct_callee);
        let (mut stalls, mut elapsed) = (0, std::time::Duration::ZERO);
        let _running = crate::progress::enter(crate::progress::Phase::Running);
        // A run inside another, or in a workspace the metaprogram around it drives, draws on
        // that run's budget; any other starts a fresh one.
        let outermost = !self.meta.perf.running() && !self.ct.interp.nested_eval;
        let steps_at_start = self.ct.interp.begin_evaluation();
        let clock = self.meta.perf.start_run();

        self.ct.executions += 1;
        let reported = self
            .ct
            .interp
            .workspaces()
            .map_or(0, |w| crate::build::Workspaces::reported_count(&w));
        // Calls are recorded for the `#run` executing, not for other code evaluated inside it.
        let plain_run = self
            .ct
            .plain_runs
            .get(&span)
            .map(|&run| (run, self.ct.interp.call_depth()));
        let outer_run = std::mem::replace(&mut self.ct.interp.run_calls.run, plain_run);
        let mut result = self.call_from_the_start(id, ctx, &mut deferred);

        elapsed += self.meta.perf.finish_run(clock);

        // Typed-code exports retain their existing effect-free retry protocol.
        // Body dependencies above resume retained frames and never replay a run.
        for _ in 0..10_000 {
            if result.is_ok() || self.ct.interp.run_effects != Some(self.ct.interp.effects) {
                break;
            }

            if let Some(code) = self.ct.interp.export_request.take() {
                self.export_code_typed(code);
            } else {
                break;
            }

            // The earlier attempt may have edited the nodes it got (built once per record):
            // the next one gets them exported anew.
            let counts: Vec<(usize, usize)> = self
                .ct
                .interp
                .code_exports
                .iter()
                .map(|(&code, exports)| (code, exports.len()))
                .collect();

            self.ct.interp.code_exports.clear();

            for (code, n) in counts {
                for _ in 0..n {
                    self.export_code_typed(code);
                }
            }

            self.ct.interp.run_effects = Some(self.ct.interp.effects);
            self.ct.interp.code_export_cursor.clear();
            self.ct.interp.run_codes.1 = 0;
            // The attempt that stalled starts over: what it reported is reported again.
            drop(
                self.ct
                    .interp
                    .workspaces()
                    .map(|w| crate::build::Workspaces::take_reported(&w, reported)),
            );
            stalls += 1;
            let clock = self.meta.perf.start_run();

            result = self.call_from_the_start(id, ctx, &mut deferred);
            elapsed += self.meta.perf.finish_run(clock);
        }

        self.note_reported(span, reported);
        self.note_run_events(span, result.is_err());
        self.note_options_read(span, options_frame.leave());
        self.ct.interp.unit_events.leave(outer_unit_events);

        let steps = steps_at_start
            .zip(self.ct.interp.step_budget)
            .map(|(start, left)| start.saturating_sub(left));

        if outermost && crate::interp::profile::run_costs() {
            let file = self.src.sources.try_get(span.file);
            let place = file.map_or_else(
                || "(compiler-made code)".to_string(),
                |file| {
                    let (line, column) = file.line_col(span.start);

                    format!(
                        "{}:{line}:{column}",
                        crate::display_path(&file.path.to_path())
                    )
                },
            );
            let library = file
                .zip(self.options.stdlib_root())
                .is_some_and(|(file, root)| {
                    self.src
                        .canon(&file.path.to_path())
                        .starts_with(self.src.canon(root))
                });

            crate::interp::profile::record_run(place, steps.unwrap_or(0), elapsed, library);
        }

        self.meta.perf.runs.push(super::perf::RunStat {
            span,
            callee,
            stalls,
            elapsed,
            steps,
            outermost,
        });
        (
            self.ct.interp.code_exports,
            self.ct.interp.code_export_cursor,
            self.ct.interp.run_codes,
        ) = outer_exports;
        self.ct.interp.export_request = None;
        self.ct.interp.missing_func = None;
        self.ct.interp.run_effects = outer;
        self.ct.interp.run_calls.run = outer_run;
        self.ct.interp.described = outer_described;
        self.ide_note_reads();

        let mut batch = Vec::new();

        for data in std::mem::take(&mut self.ct.interp.pending_data_globals) {
            let init = self
                .ct
                .program_bytes(data.address(), data.size as usize, span)?;
            let global = self.out.program.add_global(ir::Global {
                name: "compiler.global_data".into(),
                size: data.size,
                align: data.align,
                init,
                relocs: Vec::new(),
                read_only: data.read_only,
                export: None,
                section: None,
            });

            self.out
                .registered_data_segments
                .insert(global, data.segment_tag);

            if !data.read_only {
                self.out.program.reset_globals.push(global);
            }

            batch.push((global, data));
        }

        self.relocate_data_pointers(&batch);

        for (global, data) in batch {
            self.ct.interp.adopt_data_global(global, data);
        }

        if !self.ct.interp.pending_type_flags.is_empty() {
            self.apply_type_info_flags(span)?;
        }

        self.ide_note_run_reach(id);

        match result {
            Ok(values) => Ok(values),
            Err(_) if deferred.is_some() => {
                self.ct.traps += 1;
                Err(deferred.unwrap())
            }
            Err(trap) => {
                self.ct.traps += 1;
                self.src.load_reported_file(&trap);
                let d =
                    self.trap_diagnostic(&trap, "error during compile-time execution", Some(span));

                self.note_unknown(&d, span);
                Err(Box::new(d))
            }
        }
    }

    /// Makes each pointer inside the global data a run registered (a view of the build options'
    /// strings, say) a relocation to the data it points at: the bytes hold the address the
    /// compiler's own memory gave that data, which means nothing in the program and differs from
    /// one compiler process to the next. `batch` is the data not yet adopted, so its addresses are
    /// not known to the interpreter as globals yet.
    fn relocate_data_pointers(
        &mut self,
        batch: &[(ir::GlobalId, crate::interp::PendingDataGlobal)],
    ) {
        let layout = *self.ct.interp.data_layout();
        let slot = layout.pointer_size as usize;
        let own: std::collections::BTreeMap<u64, (u64, ir::GlobalId)> = batch
            .iter()
            .map(|(global, data)| {
                let start = data.address();

                (start, (start + data.size.max(1), *global))
            })
            .collect();

        for (global, _) in batch {
            let mut relocs = Vec::new();
            let init = &mut self.out.program.globals[global.0 as usize].init;

            for offset in (0..init.len().saturating_sub(slot - 1)).step_by(slot) {
                let pointer = layout.read_ptr(&init[offset..]);
                let target = match own.range(..=pointer).next_back() {
                    Some((&start, &(end, target))) if pointer < end => {
                        Some((target, pointer - start))
                    }
                    _ if self.ct.interp.is_integer_address(pointer) => None,
                    _ => self.ct.interp.global_at(pointer),
                };

                if let Some((target, addend)) = target {
                    init[offset..offset + slot].fill(0);
                    relocs.push(ir::Reloc {
                        offset: offset as u64,
                        target: ir::RelocTarget::Global(target),
                        addend: addend as i64,
                    });
                }
            }

            self.out.program.globals[global.0 as usize].relocs = relocs;
        }

        // Named at `add_global` by those addresses, so the names would differ with them too.
        let ids: Vec<ir::GlobalId> = batch.iter().map(|&(global, _)| global).collect();

        self.out.program.rekey_globals(&ids);
    }

    /// Context pointer used by compile-time code (allocated and initialized once).
    pub fn compile_time_context(&mut self, span: Span) -> Result<u64> {
        if let Some(addr) = self.ct.context {
            return Ok(addr);
        }

        let ty = match self.context_type(span) {
            Ok(ty) => ty,
            // Once the runtime support is loaded the context can be built, so a failure is a
            // real error from loading what it needs (a named import whose own `#run` failed).
            // Running on with no context would trap at the first allocation and hide it.
            Err(error) if self.ns.runtime_support.is_some() => return Err(error),
            // Early bootstrap queries can run before the context declarations are ready.
            // Zero is valid for those queries, but is not a reusable context once later runs
            // load the runtime support.
            Err(_) => return Ok(0),
        };

        // The runs that evaluate the context's own defaults have no context yet, whether this
        // built them or a variable of the type did.
        if self.ct.context_building || self.defaults_building.contains(&ty) {
            return Ok(0);
        }

        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;

        self.ct.context_building = true;
        let img = self.default_initializer(ty, span);

        self.ct.context_building = false;
        let img = img?;
        let (init, relocs) = img.map_or_default(|a| (a.bytes.clone(), a.relocs.clone()));
        let g = self.out.program.add_global(ir::Global {
            name: "compile_time_context".into(),
            size: size.max(super::compile_time::CONTEXT_CAPACITY),
            align,
            init,
            relocs,
            read_only: false,
            export: None,
            section: None,
        });

        // The record of temporary storage. Each run is given its own (`call_from_the_start`).
        if let Some(rs) = self.ns.runtime_support
            && let Ok(ts_ty) = self.module_type(rs, lang_items::modules::TEMPORARY_STORAGE, span)
        {
            let ts_size = self.size_of(ts_ty, span)?;
            // As much as a program has unless its options say otherwise: few runs need more than
            // some kilobytes, and what does not fit goes to pages of the allocator's. A sixteenth
            // of the address space when that is less: a 16-bit target's window is 48 KiB.
            let page = super::DEFAULT_TEMPORARY_STORAGE_SIZE
                .cast_unsigned()
                .min(self.options.layout().address_space() / 16);
            let mut offset = |name| -> Result<u64> {
                let member = self.find_member(ts_ty, Sym::intern(name), span)?;

                Ok(member.map_or(0, |(path, _)| flat_offset(&path)))
            };
            let (data, total, size) = (
                offset("data")?,
                offset("total_bytes_occupied")?,
                offset("size")?,
            );
            let mut init = vec![0; ts_size as usize];

            self.options
                .layout
                .write_u64(&mut init[size as usize..], page);

            let ts = self.out.program.add_scratch_global(ir::Global {
                name: "compile_time_temporary_storage".into(),
                size: ts_size,
                align: 8,
                init: init.clone(),
                relocs: Vec::new(),
                read_only: false,
                export: None,
                section: None,
            });

            self.ct.temporary.record = Some(super::temporary::Record {
                global: ts,
                start: init.into(),
                context: self.out.program.globals[g.0 as usize].size as usize,
                data,
                total,
                page,
            });

            if let Some((path, _)) = self.find_member(ty, Sym::intern("temporary_storage"), span)? {
                let off = flat_offset(&path);
                let global = &mut self.out.program.globals[g.0 as usize];

                if global.init.len() < size as usize {
                    global.init.resize(size as usize, 0);
                }

                global.relocs.push(ir::Reloc {
                    offset: off,
                    target: ir::RelocTarget::Global(ts),
                    addend: 0,
                });
            }
        }

        // Materializing a procedure value in the context needs its signature,
        // not its body. Actual calls use the owning dependency controller.
        let addr = self
            .ct
            .interp
            .global_addr(&self.out.program, g)
            .map_err(|t| Box::new(Diagnostic::new(Code::RuntimeTrap, span, t.into_message())))?;

        self.ct.context = Some(addr);
        self.ct.context_global = Some(g);
        Ok(addr)
    }

    /// A type exported by a module.
    pub fn module_type(&mut self, module: ModuleId, name: &str, span: Span) -> Result<TypeId> {
        let ids = self.module_declarations(module, Sym::intern(name))?;
        let Some(&id) = ids.first() else {
            return err(
                Code::InternalError,
                span,
                format!("internal compiler error: the module has no `{name}`"),
            );
        };

        match self.resolve_entity(id)? {
            scope::Resolved::Const {
                value: Value::Type(t),
                ..
            } => Ok(t),
            _ => err(
                Code::InternalError,
                span,
                format!("internal compiler error: `{name}` of the module is not a type"),
            ),
        }
    }

    /// `#run expr` / `#run { ... }`.
    pub fn check_run(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        flags: &[ast::Ident],
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        if self.ed.type_probe {
            return err(
                Code::ContextualTypeInference,
                span,
                "contextual type inference requires compile-time execution",
            );
        }

        if let Some(results) = self.run_on_host_twin(scope, body, flags, span)? {
            return Ok(results.into_iter().next().unwrap_or(Operand::Void));
        }

        self.note_plain_run(span, span, flags);

        if self.meta.twin {
            let results = self.run_once_in_twin(scope, body, span, |c| {
                c.check_run_inner_all(scope, body, expected, span)
            })?;
            return Ok(results.into_iter().next().unwrap_or(Operand::Void));
        }

        if !self.ed.is_live() {
            return self.check_run_inner(scope, body, expected, span);
        }

        let mark = self.ide_output_mark();
        let effects = self.ct.interp.host.effects();
        let result = self.check_run_inner(scope, body, expected, span);

        if let Ok(op) = &result {
            self.ide_note_run(span, op, mark, effects);
        }

        result
    }

    pub(super) fn check_run_inner(
        &mut self,
        scope: ScopeId,
        body: &ast::RunBody,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let results = self.check_run_inner_all(scope, body, expected, span)?;
        Ok(results.into_iter().next().unwrap_or(Operand::Void))
    }

    /// Service the runs that are ready without evaluating final assertions while an
    /// enclosing generator/body controller still owns a suspended continuation.
    /// Sources a run adds to this workspace are loaded immediately after it.
    pub(super) fn service_top_level_runs(&mut self) -> Result<()> {
        let mut progress = !self.meta.twin;

        while progress {
            progress = false;
            let mut index = 0;

            while index < self.ct.top_level_runs.len() {
                if self.diag.dependencies.running_runs.contains(&index)
                    || self.diag.dependencies.finished_runs.contains(&index)
                {
                    index += 1;
                    continue;
                }

                let (expr, scope) = self.ct.top_level_runs[index].clone();
                let misses = self.epochs.placeholder_misses;
                let traps = self.ct.traps;
                let executions = self.ct.executions;

                self.diag.dependencies.running_runs.insert(index);
                let run = crate::ide::Directive::Run(index as u32);
                let result = self.ide_in_directive(run, |c| c.eval_const(scope, &expr, None));

                self.diag.dependencies.running_runs.remove(&index);

                // Only an unexecuted thunk may be retried. Executed callers retain
                // frames in the dependency controller or fail terminally.
                if let Err(error) = &result
                    && !self.epochs.placeholders_final
                    && (self.epochs.placeholder_misses != misses
                        || self.epochs.waits_for_name(error))
                    && self.ct.traps == traps
                    && self.ct.executions == executions
                {
                    index += 1;
                    continue;
                }

                // A linter wants what the later runs do, whatever this one did.
                if !self.src.import_trace.keeps_going() {
                    result?;
                }

                self.diag.dependencies.finished_runs.insert(index);
                self.ct.runs_done += 1;
                progress = true;
                self.pull_workspace_sources()?;
                index += 1;
            }
        }

        Ok(())
    }

    /// Execute the remaining top-level runs, then their final assertions.
    pub fn run_top_level(&mut self) -> Result<()> {
        self.service_top_level_runs()?;

        if self.diag.dependencies.finished_runs.len() != self.ct.top_level_runs.len() {
            return Ok(());
        }

        while self.ct.asserts_done < self.ct.asserts.len() {
            let (assert, scope) = self.ct.asserts[self.ct.asserts_done].clone();
            let ast::AssertStmt {
                cond,
                message,
                args,
            } = &*assert;
            let misses = self.epochs.placeholder_misses;
            let at = crate::ide::Directive::Assert(self.ct.asserts_done as u32);
            let holds = self.ide_in_directive(at, |c| c.eval_assert_condition(scope, cond));

            if let Err(error) = &holds
                && !self.epochs.placeholders_final
                && (self.epochs.placeholder_misses != misses || self.epochs.waits_for_name(error))
            {
                return Ok(());
            }

            self.ct.asserts_done += 1;

            if !holds? {
                let msg = self.assert_message(scope, message.as_ref(), args)?;
                let failure = self.static_assert_failed(cond, cond.span, msg);

                if self.src.import_trace.keeps_going() {
                    continue;
                }

                return Err(Box::new(failure));
            }
        }

        Ok(())
    }

    /// Initial bytes of a global variable.
    pub fn global_initializer(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        ty: TypeId,
    ) -> Result<Arc<Aggregate>> {
        let value = self.const_value_of_type(scope, expr, ty)?;
        let size = self.size_of(ty, expr.span)?;
        let mut agg = Aggregate::zeroed(size, expr.span)?;

        self.write_value(&mut agg, 0, &value, ty, expr.span)?;
        Ok(Arc::new(agg))
    }

    /// `Source_Code_Location` constant.
    pub fn build_location_value(
        &mut self,
        ty: TypeId,
        path: &str,
        line: i64,
        col: i64,
        span: Span,
    ) -> Result<Value> {
        let size = self.size_of(ty, span)?;
        let mut agg = Aggregate {
            bytes: vec![0; size as usize],
            relocs: Vec::new(),
        };

        for (name, value) in [
            (
                "fully_pathed_filename",
                Value::String(crate::paths::program_path(path).as_bytes().into()),
            ),
            ("line_number", Value::Int(line as i128)),
            ("character_number", Value::Int(col as i128)),
        ] {
            if let Some((off, fty)) = self.member_offset(ty, name, span)? {
                self.write_value(&mut agg, off, &value, fty, span)?;
            }
        }

        Ok(Value::Bytes(Arc::new(agg)))
    }

    // Reading interpreter memory back

    /// Read a value of type `ty` at interpreter address `addr` as a constant.
    pub fn read_value(&mut self, addr: u64, ty: TypeId, span: Span) -> Result<Value> {
        match self.ty.types.kind(ty).clone() {
            TypeKind::Bool => Ok(Value::Bool(self.ct.program_bytes(addr, 1, span)?[0] != 0)),
            TypeKind::Int {
                bits,
                signed,
            } => {
                let bytes = self.ct.program_bytes(addr, bits as usize / 8, span)?;
                let raw = self.options.layout().read_uint(&bytes);

                Ok(Value::Int(crate::int_arith::wrap(
                    raw as i128,
                    bits,
                    signed,
                )))
            }
            TypeKind::Float {
                bits: 32,
            } => {
                let b = self.ct.program_bytes(addr, 4, span)?;
                Ok(Value::float(self.options.layout().read_f32(&b) as f64))
            }
            TypeKind::Float {
                ..
            } => Ok(Value::float(f64::from_bits(
                self.ct.program_u64(addr, span)?,
            ))),
            TypeKind::Enum(_) | TypeKind::Distinct(_) => {
                let r = self.ty.types.repr(ty);

                if r != ty && self.ir_ty(r).is_some() && !self.ty.types.is_pointer(r) {
                    return self.read_value(addr, r, span);
                }

                self.read_aggregate(addr, ty, span)
            }
            TypeKind::Type => {
                let p = self.ct.program_ptr(addr, span)?;
                self.type_at(p, span).map(Value::Type)
            }
            TypeKind::Code => {
                self.adopt_made_codes();
                // Any integer can be cast to `Code`; only ids of real code are usable.
                let id = self.ct.program_ptr(addr, span)?;

                if id >= self.pr.codes.len() as u64 {
                    return err(
                        Code::NotValidCode,
                        span,
                        format!("{id} is not a valid Code value"),
                    );
                }

                Ok(Value::Code(value::CodeId(id as u32)))
            }
            TypeKind::String => {
                let view = self.ty.types.builtins().view;
                let count = self.ct.program_u64(addr + view.count, span)? as usize;
                let data = self.ct.program_ptr(addr + view.data, span)?;

                Ok(Value::String(
                    self.ct.program_bytes(data, count, span)?.into(),
                ))
            }
            TypeKind::Proc(_) => {
                let p = self.ct.program_ptr(addr, span)?;

                if p == 0 {
                    return Ok(Value::Null);
                }

                if let Some(func) = self.ct.interp.func_of(p)
                    && let Some(&proc) = self.pr.func_procs.get(&func)
                {
                    return Ok(Value::Proc(proc));
                }

                self.read_aggregate(addr, ty, span)
            }
            TypeKind::Pointer(_) | TypeKind::Null => {
                let pointer = self.ct.program_ptr(addr, span)?;

                if pointer == 0 {
                    return Ok(Value::Null);
                }

                if self.ty.types.pointee(ty) == Some(TypeId::VOID)
                    && self.ct.interp.global_at(pointer).is_none()
                {
                    return Ok(Value::Int(pointer as i128));
                }

                self.read_aggregate(addr, ty, span)
            }
            TypeKind::Void => Ok(Value::Void),
            _ => self.read_aggregate(addr, ty, span),
        }
    }

    /// The text of a failed `#assert`: its message with each `%` replaced by the next argument
    /// (`#assert(cond, "type % is unsupported", T)`), `\%` kept as a literal percent.
    pub(super) fn assert_message(
        &mut self,
        scope: ScopeId,
        message: Option<&ast::Expr>,
        args: &[ast::Expr],
    ) -> Result<String> {
        let Some(message) = message else {
            return Ok(String::new());
        };
        let Value::String(text) = self.eval_const_value(scope, message)? else {
            return Ok(String::new());
        };
        let text = String::from_utf8_lossy(&text).into_owned();

        if args.is_empty() {
            return Ok(text);
        }

        let mut shown = Vec::new();

        for arg in args {
            shown.push(match self.eval_const_value(scope, arg)? {
                Value::Int(i) => i.to_string(),
                Value::Float(x, _) => x.to_string(),
                Value::Bool(b) => b.to_string(),
                Value::String(s) => String::from_utf8_lossy(&s).into_owned(),
                Value::Type(t) => self.ty.types.full_name(t),
                Value::Null => "null".to_string(),
                _ => "?".to_string(),
            });
        }

        let mut out = String::new();
        let mut next = shown.into_iter();
        let mut chars = text.chars().peekable();

        while let Some(c) = chars.next() {
            match c {
                '\\' if chars.peek() == Some(&'%') => out.push(chars.next().unwrap()),
                '%' => out.push_str(&next.next().unwrap_or_default()),
                _ => out.push(c),
            }
        }

        Ok(out)
    }
}

/// A `#run` result points at memory that cannot be read (an integer made into a string's or an
/// array's data pointer, say): an error, where reading it would crash the compiler.
fn unreadable<T>(addr: u64, span: Span) -> Result<T> {
    err(
        Code::CompileTimeValueUnreadable,
        span,
        format!("a compile-time value points to memory that cannot be read ({addr:#x})"),
    )
}

impl CompileTime {
    /// `len` bytes of compile-time memory at `addr`, which a `#run` result points to.
    pub(super) fn program_bytes(&self, addr: u64, len: usize, span: Span) -> Result<Vec<u8>> {
        match self.interp.read(addr, len) {
            Some(bytes) => Ok(bytes),
            None => unreadable(addr, span),
        }
    }

    /// The pointer at `addr` in compile-time memory.
    pub(super) fn program_ptr(&self, addr: u64, span: Span) -> Result<u64> {
        match self.interp.read_ptr(addr) {
            Some(v) => Ok(v),
            None => unreadable(addr, span),
        }
    }

    /// The `u64` at `addr` in compile-time memory.
    pub(super) fn program_u64(&self, addr: u64, span: Span) -> Result<u64> {
        match self.interp.read_u64(addr) {
            Some(v) => Ok(v),
            None => unreadable(addr, span),
        }
    }
}

impl Compiler {
    /// Register the text of an `#insert`ed string and parse it. The text is whatever a
    /// metaprogram produced, so a check with a wall-clock limit asks before taking it on and
    /// again while parsing it (every few hundred statements, not per token).
    pub(super) fn parse_inserted(&mut self, at: Span, text: Arc<str>) -> Result<ast::File> {
        self.check_not_stopped(at)?;
        let file = self.src.insert_source(at, text.clone())?;
        let host = &mut self.ct.interp.host;

        match crate::parser::parse_file_stoppable(file, &text, &mut || host.stop_requested()) {
            Some(parsed) => parsed.map_err(Box::new),
            None => Err(Box::new(super::trap_report::stopped(at))),
        }
    }
}

impl SourceState {
    /// The address (`crate::generated`) of the text generated by the `#insert` at `at`. Text
    /// inserted by generated text is named after the file the outermost one is in.
    fn insert_address(&self, at: Span, generated: &str) -> String {
        let source = self.sources.get(at.file);
        let file = match self.insert_addresses.get(&at.file) {
            Some(parent) => crate::generated::parse(parent)
                .map_or_else(|| source.path.to_string(), |site| site.file.to_string()),
            None => source.path.to_string(),
        };

        crate::generated::insert_uri(&file, &source.text, at, generated)
    }

    /// Register the text of an `#insert`ed string inserted at `at`. Inserted text may insert
    /// more (`X :: "#insert X;"`), so nesting is bounded.
    pub(super) fn insert_source(&mut self, at: Span, text: Arc<str>) -> Result<FileId> {
        const MAX_INSERT_DEPTH: u32 = 256;
        let depth = self.insert_depth.get(&at.file).map_or(1, |d| d + 1);

        if depth > MAX_INSERT_DEPTH {
            return err(
                Code::InsertStringsNested,
                at,
                format!("#insert strings are nested more than {MAX_INSERT_DEPTH} deep"),
            );
        }

        // Named after the outermost real file, so nested inserts keep a short path.
        let path = self.sources.get(at.file).path.clone();
        let path = if depth > 1 {
            path
        } else {
            SourcePath::virtual_source(format!("#insert at {path}"))
        };
        let address = crate::debugger::attached().map(|_| self.insert_address(at, &text));
        let file = self.sources.add(path, text);

        if let Some(address) = address {
            self.insert_addresses.insert(file, address);
        }

        self.insert_depth.insert(file, depth);
        self.insert_sites.insert(file, at);
        Ok(file)
    }
}

#[cfg(test)]
#[path = "consteval_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "default_probe_tests.rs"]
mod default_probe_tests;

/// How far into a struct the member at `path` is, when no pointer is followed on the way.
fn flat_offset(path: &[structs::PathStep]) -> u64 {
    path.iter()
        .map(|step| match step {
            structs::PathStep::Offset(offset) => *offset,
            structs::PathStep::Deref | structs::PathStep::UnderAligned => 0,
        })
        .sum()
}
