//! `#modify` blocks: compile-time code that may rewrite a polymorphic call's bindings.
//!
//! The block runs once per call with every polymorphic type variable (`T`, `R`, ...) in scope
//! as an assignable `Type` variable, initialized to the inferred type or to `void` when the
//! arguments did not determine it. Whatever the block leaves in the variables becomes the
//! binding; returning `false` rejects the call. On a polymorphic struct every parameter
//! (types and values) is assignable, and the final values select the instance.
use super::lower::FnCtx;
use super::scope::{EntityKind, ScopeKind};
use super::unit_cache::{ModifySlot, Taken};
use super::{
    Compiler, Diagnostic, ProcId, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, ir,
};
use crate::diagnostics::Code;
use crate::ide::Owner;
use crate::ir::Ty;
use crate::sema::{Arc, SourceState};

/// The names a `#modify` block sees: those it may assign, those it only reads, and where the
/// header declares each (a name without an entry is declared at the call).
pub(in crate::sema) struct ModifyNames {
    variables: Vec<(Sym, Value, TypeId)>,
    constants: Vec<(Sym, Value, TypeId)>,
    declared: Vec<(Sym, Span)>,
}

/// A block the cache answered, as it would have been run (`unit_cache::Taken`).
pub(in crate::sema) struct TakenModify {
    scope: ScopeId,
    block: ast::Block,
    names: ModifyNames,
    pub what: String,
    pub span: Span,
}

impl Compiler {
    /// A `#modify` block on a procedure without polymorph variables would never run: the
    /// block runs per instantiation, and such a procedure is never instantiated. Report it
    /// instead of ignoring it. A procedure with `$$` parameters is accepted: calls passing a
    /// constant bake them, and the block runs for those instances.
    pub(super) fn check_proc_modify(&mut self, id: ProcId) -> Result<()> {
        let p = self.proc(id);

        if p.lit.header.modify.is_empty() || p.is_poly || p.bindings.is_some() {
            return Ok(());
        }

        let header = p.lit.header.clone();
        let name = p.name;

        // A `#bake_arguments` copy ran the blocks where it was made.
        if header.baked
            || header.params.iter().any(|p| p.auto_bake)
            || self.pr.auto_bake_variants.values().any(|&v| v == id)
        {
            return Ok(());
        }

        self.refresh_implicit_poly(id)?;

        if self.proc(id).is_poly {
            return Ok(());
        }

        let Some(block) = header.modify.first() else {
            return Ok(());
        };
        let mut d = Diagnostic::new(
            Code::ModifyWithoutPolymorphs,
            self.src.modify_directive_span(block),
            format!("`#modify` needs polymorph variables to modify, but `{name}` has none"),
        )
        .with_label("this block never runs");
        let runtime = header
            .params
            .iter()
            .find_map(|p| Some((p.name?, p.ty.as_ref()?)));

        match runtime {
            Some((param, ty)) => {
                let ty = self.src.sources.snippet(ty.span).to_string();
                let pname = param.name;

                d = d
                    .with_replacement(
                        format!(
                            "if `{pname}` should be known at compile time, bake it: `${pname}: {ty}`"
                        ),
                        param.span,
                        format!("${pname}"),
                    )
                    .with_help(format!(
                        "`#modify` runs at compile time, once per polymorph, over the `$` \
                         parameters (`x: $T`, `$n: int`); `{pname}: {ty}` is a runtime value, \
                         so there is nothing for the block to see or change"
                    ));
            }
            None => {
                d = d.with_help(
                    "`#modify` runs at compile time, once per polymorph, over the `$` \
                     parameters (`x: $T`, `$n: int`); add one for it to work on, or remove the block",
                );
            }
        }

        Err(Box::new(d))
    }

    /// The same for a struct without parameters: its `#modify` would never run.
    pub(super) fn check_struct_modify(&self, name: Sym, lit: &ast::StructLit) -> Result<()> {
        let Some(block) = lit.modify.first() else {
            return Ok(());
        };

        if !lit.params.is_empty() {
            return Ok(());
        }

        let what = if name.as_str() == "struct" || name.as_str() == "anonymous" {
            "this struct".to_string()
        } else {
            format!("`{name}`")
        };

        Err(Box::new(
            Diagnostic::new(Code::ModifyWithoutPolymorphs,
                self.src.modify_directive_span(block),
                format!("`#modify` needs polymorph variables to modify, but {what} has none"),
            )
            .with_label("this block never runs")
            .with_help(
                "a struct's `#modify` runs at compile time over the struct's parameters \
                 (`struct (N: int) #modify { ... }`); give the struct parameters, or remove the block",
            ),
        ))
    }

    pub(super) fn run_modify(
        &mut self,
        proc: ProcId,
        header: &ast::ProcHeader,
        block: &ast::Block,
        mut bindings: Vec<(Sym, Value, TypeId)>,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        // Type variables are mutable; other bindings (baked values) are plain constants.
        let mut variables: Vec<(Sym, Value, TypeId)> = Vec::new();
        let mut constants = Vec::new();
        let mut type_vars: Vec<Sym> = super::calls::header_poly_names(header);

        for (name, value, ty) in &bindings {
            // A `$x := false` parameter is a variable of the block like a type is.
            let baked_param = header
                .params
                .iter()
                .any(|p| p.baked && p.name.is_some_and(|n| n.name == *name));

            if *ty == TypeId::TYPE {
                type_vars.push(*name);
            } else if baked_param {
                variables.push((*name, value.clone(), *ty));
            } else {
                constants.push((*name, value.clone(), *ty));
            }
        }

        for name in type_vars {
            // An inferred value variable (`$N` in `Vec($T, $N)`) is already a constant.
            if variables.iter().any(|(n, ..)| *n == name)
                || constants.iter().any(|(n, ..)| *n == name)
            {
                continue;
            }

            let initial = match bindings.iter().find(|(n, ..)| *n == name) {
                Some((_, Value::Type(t), _)) => *t,
                _ => TypeId::VOID,
            };

            variables.push((name, Value::Type(initial), TypeId::TYPE));
        }

        let scope = self.proc(proc).scope;
        let what = format!("`{}`", self.proc(proc).name);
        // A variable is declared where the header writes it (`x: $T`, `-> $R`, `$n: int`), as
        // in the body.
        let mut declared = self.poly_binders(header);

        declared.extend(
            header
                .params
                .iter()
                .filter_map(|p| p.name.map(|n| (n.name, n.span))),
        );
        let names = ModifyNames {
            variables,
            constants,
            declared,
        };
        // What the block records is the procedure's, like its result (kept for the same run
        // once compile-time code no longer runs): the body that made the call may be checked
        // again (`ide_replace_body`), answered from that result without running the block.
        let frame = self.ide_enter(Owner::Signature(proc));
        let results = self.run_modify_block(scope, block, names, &what, span);

        self.ide_leave(frame);
        let results = results?;

        for (name, value, ty) in results {
            bindings.retain(|(n, ..)| *n != name);
            bindings.push((name, value, ty));
        }

        Ok(bindings)
    }

    /// A polymorphic struct's `#modify`: every parameter is a variable the block may change
    /// (`if N < 8 then N = 8;`); the final values pick the instance.
    pub(super) fn run_struct_modify(
        &mut self,
        def_scope: ScopeId,
        name: Sym,
        lit: &ast::StructLit,
        mut bindings: Vec<(Sym, Value, TypeId)>,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        let what = format!("`{name}`");

        let declared: Vec<(Sym, Span)> = lit
            .params
            .iter()
            .filter_map(|p| p.name.map(|n| (n.name, n.span)))
            .collect();

        for block in &lit.modify {
            let names = ModifyNames {
                variables: bindings,
                constants: Vec::new(),
                declared: declared.clone(),
            };

            bindings = self.run_modify_block(def_scope, block, names, &what, span)?;
        }

        Ok(bindings)
    }

    /// Run a `#modify` block with `names.variables` assignable and `names.constants` in scope,
    /// returning the variables' final values. `what` names the procedure or struct in the
    /// rejection error. An editor compile remembers what each run returned, to answer the same
    /// run once compile-time code no longer runs (see `ProcState::modify_results`).
    fn run_modify_block(
        &mut self,
        def_scope: ScopeId,
        block: &ast::Block,
        names: ModifyNames,
        what: &str,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        let values = names
            .variables
            .iter()
            .chain(&names.constants)
            .map(|(name, value, ty)| (*name, super::instance_key_value(value, *ty)))
            .collect();
        let key = (block.span, def_scope, values);
        let name = what.trim_matches('`');

        if self.keeps_modify_answers() {
            if let Some(result) = self.modify_answered(&key, span) {
                return result;
            }

            let run = self.modify_run(key.clone());
            let result = self.without_reentry(key, name, |c| {
                c.run_modify_block_quoted(def_scope, block, names, what, span)
            });

            self.modify_ran(run, &result);

            return result;
        }

        if !self.ed.is_live() {
            return self.without_reentry(key, name, |c| {
                c.run_modify_block_quoted(def_scope, block, names, what, span)
            });
        }

        // A type probe never runs compile-time code, but it may reuse a run that already happened.
        let probe = self.ed.type_probe && !self.ed.quoted_probe;

        if (self.ct.interp.is_closed() || probe)
            && let Some(result) = self.pr.modify_results.get(&key)
        {
            // The rejection names the call that was refused, which is not the call the run was
            // made for when a body is checked again.
            return result.clone().map_err(|mut error| {
                if error.code == Code::ModifyRejectedArguments {
                    error.span = span;
                }

                error
            });
        }

        let result = self.without_reentry(key.clone(), name, |c| {
            c.run_modify_block_quoted(def_scope, block, names, what, span)
        });

        if !self.ct.interp.is_closed() && !probe {
            self.pr.modify_results.insert(key, result.clone());
        }

        result
    }

    /// A probe of quoted code runs the block, which picks the types the probe reports, as
    /// ordinary compile-time code.
    fn run_modify_block_quoted(
        &mut self,
        def_scope: ScopeId,
        block: &ast::Block,
        names: ModifyNames,
        what: &str,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        if !self.ed.quoted_probe {
            return self.run_modify_block_now(def_scope, block, names, what, span);
        }

        let type_probe = std::mem::take(&mut self.ed.type_probe);

        self.ed.quoted_probe = false;
        let result = self.run_modify_block_now(def_scope, block, names, what, span);

        self.ed.type_probe = type_probe;
        self.ed.quoted_probe = true;
        result
    }

    fn run_modify_block_now(
        &mut self,
        def_scope: ScopeId,
        block: &ast::Block,
        names: ModifyNames,
        what: &str,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        let slot = self.modify_slot(block.span, what, &names.variables, &names.constants, span);
        let verify = self.options.verify_stored_bodies;

        if let (ModifySlot::Kept(answer), false) = (&slot, verify)
            && let Some(result) = self.modify_replay(answer, what, span)
        {
            self.count_use(|u| u.modify_hit += 1);
            self.effects_answered();
            self.note_taken(Taken::Modify(
                Box::new(TakenModify {
                    scope: def_scope,
                    block: block.clone(),
                    names,
                    what: what.to_string(),
                    span,
                }),
                Arc::clone(answer),
            ));

            return result;
        }

        let mark = self.run_mark();
        let before = self.effect_counts_now();
        let result = self.run_modify_block_thunk(def_scope, block, names, what, span);

        self.effects_modify_run(&before);

        // What the block left behind is in no log.
        if self.compile_time_state_changed() {
            self.effects_taint();
        }

        self.modify_keep(slot, &mark, block.span.file, what, &result);
        result
    }

    /// Runs a block that the cache answered.
    pub(in crate::sema) fn rerun_modify(
        &mut self,
        taken: TakenModify,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        self.run_modify_block_thunk(
            taken.scope,
            &taken.block,
            taken.names,
            &taken.what,
            taken.span,
        )
    }

    fn run_modify_block_thunk(
        &mut self,
        def_scope: ScopeId,
        block: &ast::Block,
        names: ModifyNames,
        what: &str,
        span: Span,
    ) -> Result<Vec<(Sym, Value, TypeId)>> {
        let ModifyNames {
            variables,
            constants,
            declared,
        } = names;
        // Where the editor finds a name's declaration: in the header, not at the call.
        let declared_at = |name: Sym| {
            declared
                .iter()
                .find_map(|&(n, at)| (n == name).then_some(at))
                .unwrap_or(span)
        };
        let module = self.scope(def_scope).module;
        let sig = ir::Sig {
            params: vec![Ty::Ptr],
            returns: vec![Ty::I8],
            conv: ir::Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };
        // The block's lines are in the file it is written in; a definition scope may name none.
        let mut f = FnCtx::new("modify".into(), sig, block.span.file);

        f.compile_time = true;
        f.b.func.origin = ir::FuncOrigin::Modify;
        f.take_context_param(f.b.param(0));
        // `return false, "message"`: the optional message goes to a global (empty by default).
        let message = self.out.program.add_scratch_global(ir::Global {
            name: "modify.message".into(),
            size: 16,
            align: 8,
            init: Vec::new(),
            relocs: Vec::new(),
            read_only: false,
            export: None,
            section: None,
        });
        let message_addr = f.b.global_addr(message);

        f.return_types = vec![TypeId::BOOL, TypeId::STRING];
        f.return_outs = vec![None, Some(message_addr)];
        f.named_results = vec![None, Some(message_addr)];
        let scope = self.new_scope(ScopeKind::Proc, Some(def_scope), module, None);
        let depth = self.scope(scope).proc_depth;

        for (name, value, ty) in constants {
            self.add_const(scope, name, declared_at(name), value, ty);
        }

        let mut globals = Vec::new();

        for (name, value, ty) in variables {
            let size = self.size_of(ty, span)?.max(8);
            let global = self.out.program.add_scratch_global(ir::Global {
                name: format!("modify.{name}"),
                size,
                align: 8,
                init: Vec::new(),
                relocs: Vec::new(),
                read_only: false,
                export: None,
                section: None,
            });
            let addr = f.b.global_addr(global);
            let val = self.materialize(&mut f, &value, ty, span)?;

            self.store_value(&mut f, ty, addr, val, span)?;
            self.add_entity(
                scope,
                name,
                declared_at(name),
                EntityKind::Local {
                    ty,
                    addr,
                    depth,
                },
                false,
            );
            globals.push((name, ty, global));
        }

        let inner = self.new_block_scope(scope, block.span);

        match self.modify_answering_call(&mut f, inner, block)? {
            Some(call) => self.with_open_block(|c| {
                c.check_block_stmts(&mut f, inner, std::slice::from_ref(&call))
            })?,
            None => self.with_open_block(|c| c.check_block_stmts(&mut f, inner, &block.stmts))?,
        }

        if !f.b.is_terminated() {
            let accept = f.b.iconst(Ty::I8, 1);

            f.b.ret(vec![accept]);
        }

        let results = self.call_thunk(f, span)?;

        if results.first().copied().unwrap_or(0).trailing_zeros() >= 8 {
            let addr = self
                .ct
                .interp
                .global_addr(&self.out.program, message)
                .map_err(|t| {
                    Box::new(Diagnostic::new(Code::RuntimeTrap, span, t.into_message()))
                })?;
            let text = match self.read_value(addr, TypeId::STRING, span)? {
                Value::String(s) if !s.is_empty() => format!(": {}", String::from_utf8_lossy(&s)),
                _ => String::new(),
            };

            return err(
                Code::ModifyRejectedArguments,
                span,
                format!("#modify rejected the arguments to {what}{text}"),
            );
        }

        let mut out = Vec::new();

        for (name, ty, global) in globals {
            let addr = self
                .ct
                .interp
                .global_addr(&self.out.program, global)
                .map_err(|t| {
                    Box::new(Diagnostic::new(Code::RuntimeTrap, span, t.into_message()))
                })?;

            out.push((name, self.read_value(addr, ty, span)?, ty));
        }

        Ok(out)
    }

    /// The statement that runs a `#modify` written without braces and returns what it says:
    /// `#modify name` ([`Self::modify_call_by_name`]), or `#modify check(T)` of a `bool`
    /// procedure, whose `false` rejects the call. `None` leaves the block's statements to run:
    /// a braced block, or a macro, which returns from the block itself.
    fn modify_answering_call(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        block: &ast::Block,
    ) -> Result<Option<ast::Stmt>> {
        let [
            ast::Stmt {
                kind: ast::StmtKind::Expr(expr),
                ..
            },
        ] = block.stmts.as_slice()
        else {
            return Ok(None);
        };

        // A braced block's span starts at its `{`, not at its one statement.
        if block.span != expr.span {
            return Ok(None);
        }

        let ast::ExprKind::Call {
            callee, ..
        } = &expr.kind
        else {
            return self.modify_call_by_name(f, scope, block);
        };
        let super::lower::Operand::Procs(procs) = self.check_expr(f, scope, callee, None)? else {
            return Ok(None);
        };

        for &id in &procs {
            let (is_macro, def_scope) = (self.proc(id).is_macro, self.proc(id).scope);
            let header = self.proc(id).lit.header.clone();
            let Some(first) = header.returns.first().and_then(|r| r.ty.as_ref()) else {
                return Ok(None);
            };

            if is_macro || self.eval_type(def_scope, first).ok() != Some(TypeId::BOOL) {
                return Ok(None);
            }
        }

        Ok(Some(return_of(expr.clone())))
    }

    /// `#modify name`, with no argument list: the statement that calls the procedure `name`,
    /// each of whose parameters receives the variable of the same name, by address when the
    /// parameter is a pointer. What the procedure returns is the block's answer.
    ///
    /// ```jai
    /// widen :: (T: *Type) -> bool { if T.* == u8  T.* = u32;  return true; }
    /// twice :: (x: $T) -> T #modify widen { return x * 2; }
    /// ```
    fn modify_call_by_name(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        block: &ast::Block,
    ) -> Result<Option<ast::Stmt>> {
        let [
            ast::Stmt {
                kind: ast::StmtKind::Expr(callee),
                ..
            },
        ] = block.stmts.as_slice()
        else {
            return Ok(None);
        };

        let named = matches!(
            callee.kind,
            ast::ExprKind::Ident(_, _) | ast::ExprKind::Member(..)
        );
        let procs = match named.then(|| self.check_expr(f, scope, callee, None)) {
            Some(checked) => match checked? {
                super::lower::Operand::Procs(procs) => procs,
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let &[id] = procs.as_slice() else {
            return err(
                Code::CallProcedureNeedsProcedure,
                callee.span,
                "`#modify` without a block needs the name of one procedure",
            );
        };
        let header = self.proc(id).lit.header.clone();
        let at = callee.span;
        let args = header
            .params
            .iter()
            .filter_map(|p| {
                let name = p.name?;
                let mut value = ast::Expr::new(
                    ast::ExprKind::Ident(name.name, crate::ast::AstId::fresh()),
                    at,
                );
                let pointer = p
                    .ty
                    .as_ref()
                    .is_some_and(|ty| matches!(ty.kind, ast::ExprKind::Unary(ast::UnOp::Star, _)));

                if pointer {
                    value =
                        ast::Expr::new(ast::ExprKind::Unary(ast::UnOp::Star, Box::new(value)), at);
                }

                Some(ast::Arg {
                    name: None,
                    target: None,
                    context: false,
                    spread: false,
                    value,
                })
            })
            .collect();
        let call = ast::Expr::new(
            ast::ExprKind::Call {
                callee: Box::new(callee.clone()),
                args,
                hint: ast::CallHint::None,
                id: crate::ast::AstId::fresh(),
            },
            at,
        );

        // A procedure that returns nothing (a macro that returns from the block itself) is
        // only called.
        Ok(Some(if header.returns.is_empty() {
            ast::Stmt {
                kind: ast::StmtKind::Expr(call),
                span: at,
                notes: ast::Notes::default(),
            }
        } else {
            return_of(call)
        }))
    }
}

/// `return value;`, for a `#modify` written as a call.
fn return_of(value: ast::Expr) -> ast::Stmt {
    let span = value.span;

    ast::Stmt {
        kind: ast::StmtKind::Return {
            values: vec![ast::Arg {
                name: None,
                target: None,
                context: false,
                spread: false,
                value,
            }],
            backtick: false,
            macro_constant: false,
        },
        span,
        notes: ast::Notes::default(),
    }
}

impl SourceState {
    /// The `#modify` directive in front of `block`, or the block when it cannot be found.
    fn modify_directive_span(&self, block: &ast::Block) -> Span {
        let span = block.span;
        let Some(file) = self.sources.try_get(span.file) else {
            return span;
        };
        let text = &file.text;

        match text
            .get(..span.start as usize)
            .and_then(|t| t.rfind("#modify"))
        {
            Some(at) => Span {
                file: span.file,
                start: at as u32,
                end: at as u32 + "#modify".len() as u32,
            },
            None => span,
        }
    }
}
