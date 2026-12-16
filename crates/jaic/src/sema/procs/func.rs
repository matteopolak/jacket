//! IR functions for procedures: entry-point wrappers, naming and library resolution.
use super::model::{BodyState, ProcTarget};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::ir::Ty;
use crate::sema::lower::FnCtx;
use crate::sema::speculative::FirstUse;
use crate::sema::value::Aggregate;
use crate::sema::{
    Compiler, Diagnostic, FileId, ProcId, Result, ScopeId, Span, ast, err, ir, scope,
};

impl Compiler {
    /// The callable target of a procedure, reserving it (and queueing its body) on first use.
    pub fn proc_func(&mut self, id: ProcId, span: Span) -> Result<ProcTarget> {
        self.ide_note_proc_use(id);

        if let Some(t) = self.proc(id).target {
            crate::sema::speculative::refuse_provisional(t, &self.out.program);
            self.queue_probed_body(id);

            return Ok(t);
        }

        self.first_use(FirstUse::Target(id), |c| {
            c.make_proc_target(id, span, false)
        })
    }

    /// `proc_func` for a call or a procedure's address, whose IR only names the function by id: a
    /// speculative body may be handed a provisional one.
    pub fn proc_func_in_code(&mut self, id: ProcId, span: Span) -> Result<ProcTarget> {
        self.ide_note_proc_use(id);

        if let Some(t) = self.proc(id).target {
            self.queue_probed_body(id);
            return Ok(t);
        }

        self.first_use(FirstUse::Target(id), |c| c.make_proc_target(id, span, true))
    }

    /// Queues the body of a procedure a contextual type probe gave a target but no body to
    /// check, now that something other than a probe uses it. A probe never runs the
    /// compile-time code it expands, so the procedures it reaches (those a macro expansion it
    /// abandoned made) are not the program's, and their bodies are not checked for it.
    fn queue_probed_body(&mut self, id: ProcId) {
        if !self.ed.type_probe {
            self.queue_unprobed_body(id);
        }
    }

    /// Queues the body of every procedure a default image points at. The image is kept for the
    /// type, so a probe that built it built it for the program: the procedures its fields name
    /// are the program's too.
    pub(in crate::sema) fn queue_image_bodies(&mut self, image: &Aggregate) {
        for reloc in &image.relocs {
            if let ir::RelocTarget::Func(func) = reloc.target
                && let Some(&id) = self.pr.func_procs.get(&func)
            {
                self.queue_unprobed_body(id);
            }
        }
    }

    fn queue_unprobed_body(&mut self, id: ProcId) {
        if self.proc(id).body_state != BodyState::NotNeeded || !self.proc(id).probed_body {
            return;
        }

        self.pr.procs[id.0 as usize].probed_body = false;

        if self.defers_body(id) {
            self.pr.procs[id.0 as usize].body_state = BodyState::Deferred;
            self.pr.deferred_bodies += 1;
        } else {
            self.pr.procs[id.0 as usize].body_state = BodyState::Queued;
            crate::sema::body_probe::enqueued(id.0);
            self.pr.body_queue.push(id);
        }
    }

    /// The part of `proc_func` that runs once: the procedure has no target yet.
    fn make_proc_target(&mut self, id: ProcId, span: Span, in_code: bool) -> Result<ProcTarget> {
        if self.proc(id).is_macro {
            return Err(Box::new(
                Diagnostic::new(
                    Code::ProcMacro,
                    span,
                    format!(
                        "macro `{}` cannot be used as a procedure value",
                        self.proc(id).name
                    ),
                )
                .with_help(
                    "a macro is expanded where it is called: call it, or call it inside a procedure",
                ),
            ));
        }

        let sig = self.signature(id, span)?;
        let ir_sig = self.ir_sig(sig.ty, span)?;
        let header = self.proc(id).lit.header.clone();
        let name = self.proc(id).name;

        // `#entry_point` declarations stand for the program's `main`.
        if lit_is_entry_point(&header) && !self.proc(id).lit.has_body() {
            let func = self.entry_point_wrapper(id, span)?;
            let target = ProcTarget::Func(func);

            self.pr.set_proc_target(id, target);

            return Ok(target);
        }

        let target = if let Some(foreign) = &header.foreign {
            if sig.returns.len() > 1 {
                return err(
                    Code::ProcMust,
                    self.proc(id).span,
                    format!(
                        "foreign procedure `{name}` returns {} values, but the C calling convention returns one",
                        sig.returns.len()
                    ),
                );
            }

            let scope = self.proc(id).scope;
            let library = match &foreign.library {
                Some(lib_ident) => self.resolve_library(scope, lib_ident)?,
                None => None,
            };
            let symbol = match &foreign.name {
                ast::ForeignName::Named(s) => s.to_string(),
                ast::ForeignName::Default => name.to_string(),
            };
            let foreign = ir::Foreign {
                symbol,
                library,
                sig: ir_sig,
                is_data: false,
            };

            if in_code && let Some(target) = self.provisional_foreign(id, foreign.clone()) {
                return Ok(target);
            }

            ProcTarget::Foreign(self.out.program.add_foreign(foreign))
        } else if let Some(llvm) = llvm_intrinsic(&header).filter(|_| !self.proc(id).lit.has_body())
        {
            // `#intrinsic "llvm.x"`: a call to the LLVM intrinsic itself. It exists only in
            // native code; the interpreter cannot resolve the symbol.
            let foreign = ir::Foreign {
                symbol: llvm.to_string(),
                library: None,
                sig: ir_sig,
                is_data: false,
            };

            if in_code && let Some(target) = self.provisional_foreign(id, foreign.clone()) {
                return Ok(target);
            }

            ProcTarget::Foreign(self.out.program.add_foreign(foreign))
        } else if !self.proc(id).lit.has_body() {
            if header.flags.intrinsic() || header.flags.compiler() {
                // Intrinsics are expanded at call sites; a reference as a value gets a wrapper later.
                let key = self.proc_key(id);
                let func = self.out.program.reserve_func(name.to_string(), key);

                self.pr.procs[id.0 as usize].body_state = BodyState::Queued;
                crate::sema::body_probe::enqueued(id.0);
                self.pr.body_queue.push(id);
                ProcTarget::Func(func)
            } else {
                // `#elsewhere` or a declaration without body: resolve as a process symbol.
                let foreign = ir::Foreign {
                    symbol: name.to_string(),
                    library: None,
                    sig: ir_sig,
                    is_data: false,
                };

                if in_code && let Some(target) = self.provisional_foreign(id, foreign.clone()) {
                    return Ok(target);
                }

                ProcTarget::Foreign(self.out.program.add_foreign(foreign))
            }
        } else {
            let display = self.proc_display_name(id);

            if in_code && let Some(target) = self.provisional_target(id, display.clone(), &ir_sig) {
                return Ok(target);
            }

            let key = self.proc_key(id);
            let func = self.out.program.reserve_func_with_sig(display, ir_sig, key);

            if self.ed.type_probe {
                self.pr.procs[id.0 as usize].probed_body = true;
            } else if self.defers_body(id) {
                self.pr.procs[id.0 as usize].body_state = BodyState::Deferred;
                self.pr.deferred_bodies += 1;
            } else {
                self.pr.procs[id.0 as usize].body_state = BodyState::Queued;
                crate::sema::body_probe::enqueued(id.0);
                self.pr.body_queue.push(id);
            }

            ProcTarget::Func(func)
        };

        self.pr.set_proc_target(id, target);

        if self.pr.runtime_interpreter_assertion == Some(id) {
            let ProcTarget::Func(func) = target else {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: private interpreter assertion handler must be defined in Jai",
                );
            };
            let hook = crate::interp::Hook::AssertionFailed {
                context: sig.has_context,
                location: self.location_layout(span)?,
            };
            let hooks = self.ct.interp.hooks.len().max(func.0 as usize + 1);

            self.ct.interp.hooks.resize(hooks, None);
            self.ct.interp.hooks[func.0 as usize] = Some(hook);
        }

        if let ProcTarget::Func(func) = target {
            self.pr.func_procs.insert(func, id);

            if header.flags.compiler() {
                let operation_name = header
                    .flags
                    .builtin_name
                    .as_deref()
                    .unwrap_or(name.as_str());
                let hook = if let Some(operation) =
                    crate::build::public_api::Operation::from_name(operation_name)
                {
                    let binding = crate::build::public_api::bind(self, id, operation, span)?;
                    let index = self.ct.interp.public_bindings.len();

                    self.ct.interp.public_bindings.push(binding);

                    if matches!(
                        operation,
                        crate::build::public_api::Operation::TypeTable
                            | crate::build::public_api::Operation::RuntimeInfo
                    ) {
                        self.ty.table_funcs.insert(func);

                        if let Some(workspaces) = self.ct.interp.workspaces() {
                            crate::build::Workspaces::note_type_table_used(&workspaces);
                        }
                    }

                    crate::interp::Hook::PublicCompiler(index)
                } else {
                    crate::interp::Hook::for_compiler_proc(
                        operation_name,
                        !header.flags.no_context(),
                    )
                    .unwrap_or(crate::interp::Hook::UnsupportedCompiler(func))
                };
                let i = func.0 as usize;

                if self.ct.interp.hooks.len() <= i {
                    self.ct.interp.hooks.resize(i + 1, None);
                }

                self.ct.interp.hooks[i] = Some(hook);
            }
        }

        Ok(target)
    }

    /// Body of an `#entry_point` declaration: call the program's `main` and
    /// convert its result (if any) to the declared return type.
    fn entry_point_wrapper(&mut self, id: ProcId, span: Span) -> Result<ir::FuncId> {
        let sig = self.signature(id, span)?;
        let ir_sig = self.ir_sig(sig.ty, span)?;
        let key = self.proc_key(id);
        let func = self.out.program.reserve_func("__entry_point".into(), key);

        // Set before the body is made, for a `main` that reaches the entry point again.
        self.pr.set_proc_target(id, ProcTarget::Func(func));
        let made = self.entry_point_body(id, func, sig, ir_sig, span);

        if made.is_err() {
            // `main` is unusable: a later use must meet the same error, not call this function
            // with nothing in it.
            self.pr.clear_proc_target(id, func);
        }

        made
    }

    /// The entry point made before the program had a `main`, made again now that no more code
    /// is coming. Records in `lacks_main` that there is still no `main`.
    pub(in crate::sema) fn finish_pending_entry(&mut self) -> Result<()> {
        let Some((id, func)) = self.pr.pending_entry.take() else {
            return Ok(());
        };
        let span = self.proc(id).span;
        let sig = self.signature(id, span)?;
        let ir_sig = self.ir_sig(sig.ty, span)?;

        self.entry_point_body(id, func, sig, ir_sig, span)?;

        self.pr.lacks_main = self.pr.pending_entry.take().is_some();

        Ok(())
    }

    /// `entry_point_wrapper`'s body for `func`: the call to `main`.
    fn entry_point_body(
        &mut self,
        id: ProcId,
        func: ir::FuncId,
        sig: std::sync::Arc<super::Signature>,
        ir_sig: ir::Sig,
        span: Span,
    ) -> Result<ir::FuncId> {
        // No `main` yet: a build metaprogram has none, and inserted code may declare it later.
        // The entry point stops the program for now; `finish_program` makes it again and fails
        // then if `main` is still missing and an executable is written. The editor checks every
        // body in the project's files, also a vendored one.
        let Some(main) = self.program_main(span)? else {
            if !self.ed.checks_every_body() {
                self.pr.pending_entry = Some((id, func));
            }

            let mut f = FnCtx::new("__entry_point".into(), ir_sig.clone(), FileId(0));

            f.b.intrinsic(ir::Intrinsic::Trap, Vec::new(), &[]);
            let rets = ir_sig.returns.iter().map(|&t| f.b.iconst(t, 0)).collect();

            f.b.ret(rets);
            self.out.program.funcs[func.0 as usize] = Some(f.b.finish());

            return Ok(func);
        };
        let main_sig = self.signature(main, span)?;

        if !main_sig.params.is_empty() {
            let name = &self.options.entry_point();

            return err(
                Code::ProcMust,
                self.proc(main).span,
                format!("`{name}` must not take parameters"),
            );
        }

        // A primitive or compile-time-only procedure has no runtime body to start the program in.
        let flags = &self.proc(main).lit.header.flags;
        let kind = if flags.has(ast::ProcBits::INTRINSIC) {
            Some("an intrinsic")
        } else if flags.has(ast::ProcBits::COMPILER) {
            Some("marked `#compiler`")
        } else if flags
            .other
            .iter()
            .any(|f| f.name.as_str() == "compile_time")
        {
            Some("compile-time only")
        } else {
            None
        };

        if let Some(kind) = kind {
            let name = &self.options.entry_point();

            return err(
                Code::ProcMust,
                self.proc(main).span,
                format!("`{name}` must not be {kind}"),
            );
        }

        // The value `main` returns is the exit status, so only an integer has a meaning.
        let returns_status = match main_sig.returns.as_slice() {
            [] => true,
            [ty] => self.ty.types.is_integer(*ty),
            _ => false,
        };

        if !returns_status {
            let name = &self.options.entry_point();

            return err(
                Code::ProcMust,
                self.proc(main).span,
                format!("`{name}` must return nothing or one integer"),
            );
        }

        let ProcTarget::Func(main_func) = self.proc_func(main, span)? else {
            return err(
                Code::ProcMustBody,
                self.proc(main).span,
                format!("`{}` must have a body", self.options.entry_point()),
            );
        };
        let main_ir = self.ir_sig(main_sig.ty, span)?;
        let mut f = FnCtx::new("__entry_point".into(), ir_sig, FileId(0));
        let mut args = Vec::new();

        if main_sig.has_context {
            args.push(if sig.has_context {
                f.b.param(0)
            } else {
                f.b.iconst(Ty::Ptr, 0)
            });
        }

        let mut results =
            f.b.call(ir::Callee::Func(main_func), args, &main_ir.returns);
        let mut rets = Vec::new();

        if let Some(&rt) = sig.returns.first() {
            let want = self.ir_ty(rt).unwrap_or(Ty::I32);
            let v = match (results.next(), main_sig.returns.first()) {
                (Some(r), Some(&mt)) => {
                    let have = f.b.val_ty(r);

                    match have
                        .size(&self.options.layout())
                        .cmp(&want.size(&self.options.layout()))
                    {
                        std::cmp::Ordering::Greater => f.b.conv(ir::ConvOp::Trunc, have, want, r),
                        std::cmp::Ordering::Less => {
                            let signed = self.ty.types.int_info(mt).is_some_and(|i| i.1);
                            let op = if signed {
                                ir::ConvOp::SExt
                            } else {
                                ir::ConvOp::ZExt
                            };

                            f.b.conv(op, have, want, r)
                        }
                        std::cmp::Ordering::Equal => r,
                    }
                }
                _ => f.b.iconst(want, 0),
            };

            rets.push(v);
        }

        f.b.ret(rets);
        self.out.program.funcs[func.0 as usize] = Some(f.b.finish());
        Ok(func)
    }

    fn proc_display_name(&self, id: ProcId) -> String {
        let p = self.proc(id);

        if p.bindings.is_some() {
            format!("{}#{}", p.name, p.instance_hash as u32)
        } else {
            p.name.to_string()
        }
    }

    pub(in crate::sema) fn resolve_library(
        &mut self,
        scope: ScopeId,
        ident: &ast::Ident,
    ) -> Result<Option<usize>> {
        let ids = self.lookup(scope, ident.name)?;
        let Some(&e) = ids.first() else {
            let name = ident.name;

            return Err(Box::new(
                Diagnostic::new(Code::UnknownLibrary, ident.span, format!("unknown library `{name}`"))
                    .with_label("no library of this name is declared here")
                    .with_help(format!(
                        "declare it with `{name} :: #library \"path/to/lib{name}\";` (or `#system_library`); a declaration under `#if OS == ...` exists only for that OS"
                    )),
            ));
        };

        match self.resolve_entity(e)? {
            scope::Resolved::Library(l) => Ok(Some(self.ns.libraries[l.0 as usize].ir)),
            _ => Err(Box::new(
                Diagnostic::new(
                    Code::ProcNotLibrary,
                    ident.span,
                    format!("`{}` is not a library", ident.name),
                )
                .with_help("`#foreign` names a library declared with `name :: #library \"...\";`"),
            )),
        }
    }
}

pub(in crate::sema) fn lit_is_entry_point(header: &ast::ProcHeader) -> bool {
    header
        .flags
        .other
        .iter()
        .any(|f| f.name.as_str() == "entry_point")
}

/// The LLVM intrinsic an `#intrinsic "llvm.name"` declaration binds to.
pub(in crate::sema) fn llvm_intrinsic(header: &ast::ProcHeader) -> Option<&str> {
    let name = header.flags.builtin_name.as_deref()?;
    (header.flags.intrinsic() && name.starts_with("llvm.")).then_some(name)
}
