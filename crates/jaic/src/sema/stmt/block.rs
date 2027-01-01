//! Checking blocks and dispatching on the kind of statement.
use crate::ast::{ExprKind as E, StmtKind as S};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::ide::StmtRecovery;
use crate::ir::Ty;
use crate::sema::block_names::DeclaredBy;
use crate::sema::convert::Facts;
use crate::sema::lower::{DeferAction, DeferEntry, FnCtx, Operand};
use crate::sema::opened_enums::{body_constants, unnamed_enum_name};
use crate::sema::scope::{EntityKind, ScopeKind};
use crate::sema::{Arc, Compiler, Diagnostic, Result, ScopeId, Span, ast, err, err_help, scope};

impl Compiler {
    /// Rejects `a = b = c`, which only an assignment with a value would allow, and suggests the
    /// list that means it: `a, b = c`.
    fn reject_chained_assign(
        &self,
        op: ast::AssignOp,
        lhs: &[ast::Expr],
        rhs: &[ast::Expr],
        span: Span,
    ) -> Result<()> {
        let (ast::AssignOp::Assign, [first]) = (op, rhs) else {
            return Ok(());
        };
        let links: Vec<_> =
            std::iter::successors(chain_link(first), |(_, next)| chain_link(next)).collect();
        let Some(&(_, value)) = links.last() else {
            return Ok(());
        };

        // A compound assignment ends the chain: it changes one variable, which no list says.
        if matches!(value.kind, E::Assign { .. }) {
            return Ok(());
        }

        let targets: Vec<&str> = lhs
            .iter()
            .chain(links.iter().map(|(target, _)| *target))
            .map(|e| self.src.sources.snippet(e.span))
            .collect();
        let list = format!(
            "{} = {}",
            targets.join(", "),
            self.src.sources.snippet(value.span)
        );
        let whole = Span {
            end: first.span.end,
            ..span
        };

        Err(Box::new(
            Diagnostic::new(
                Code::AssignNoValue,
                first.span,
                "an assignment has no value",
            )
            .with_replacement(
                format!("to give them all the same value, write `{list};`"),
                whole,
                list,
            ),
        ))
    }

    /// Check statements in `scope` (no new scope is opened).
    pub fn check_block_stmts(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmts: &[ast::Stmt],
    ) -> Result<()> {
        // `#import` in a body is visible to the whole module, also before the statement.
        let file_scope = self.file_scope_of(scope);

        self.hoist_body_imports(file_scope, stmts, false);

        // So is a `#load`: the code before it can use what the file declares.
        for stmt in stmts {
            if let S::Load {
                path,
                span,
            } = &stmt.kind
            {
                self.load_from_body(scope, path, *span)?;
            }
        }

        // Constants are visible throughout their block, also before their declaration.
        let mut failed = None;

        for stmt in stmts {
            if let Err(error) = self.hoist_constants(f, scope, stmt) {
                self.check_block_error_ide(f, &mut failed, error)?;
            }
        }

        for stmt in stmts {
            self.check_block_stmt_ide(f, scope, stmt, &mut failed)?;
        }

        failed.map_or(Ok(()), Err)
    }

    /// Declares the constants of `stmt`, a statement of the block with the scope `scope`, once.
    fn hoist_constants(&mut self, f: &mut FnCtx, scope: ScopeId, stmt: &ast::Stmt) -> Result<()> {
        let first = match &stmt.kind {
            S::Decl(decl) => !decl.backtick && f.hoisted_consts.insert((scope, decl.id)),
            S::Expr(value) if matches!(value.kind, E::Enum(_)) => {
                self.scope_names(scope, unnamed_enum_name(value)).is_none()
            }
            _ => false,
        };

        if first {
            for decl in body_constants(stmt)? {
                self.declare_local_consts(scope, scope, &decl)?;
            }
        }

        Ok(())
    }

    /// Keep checking independent statements for editor facts, but return a real error
    /// for the body afterward. Invalid IR must never become an executable procedure.
    fn check_block_stmt_ide(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::Stmt,
        failed: &mut Option<Box<Diagnostic>>,
    ) -> Result<()> {
        // A body can have any number of statements (a metaprogram wrote it): the limit of an
        // editor's check ends it here, and is not kept for later like an error of the statement.
        self.check_not_stopped(stmt.span)?;

        if let Err(error) = self.check_block_stmt(f, scope, stmt) {
            match (
                self.ed
                    .stmt_failed(error.code, matches!(stmt.kind, S::Decl(_))),
                &stmt.kind,
            ) {
                (StmtRecovery::Propagate, _) => return Err(error),
                // Unknown values, not wrong ones: the statement's names stay declared (as
                // stand-ins) so the statements after it check without cascading errors.
                (StmtRecovery::Salvage, _) => self.sketch_salvage(f, scope, stmt),
                // A declaration whose initializer failed still declares its names (as the
                // declared type or a stand-in), so later uses do not report them unknown.
                (StmtRecovery::Declare, S::Decl(decl)) => self.ide_sketch_declare(f, scope, decl),
                _ => {}
            }

            self.check_block_error_ide(f, failed, error)?;
        }

        Ok(())
    }

    /// Add cleanup to the innermost region, or with `owner` (position, region serial) to an
    /// enclosing one. Cleanup in an enclosing region runs only once its statement has run, so
    /// it carries a flag the statement sets.
    fn register_defer(
        &mut self,
        f: &mut FnCtx,
        mut entry: DeferEntry,
        owner: Option<(usize, usize)>,
    ) {
        if let Some((at, caller)) = owner {
            let active = f.b.entry_slot(Ty::I8, 1, 1, None);

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                record.cleanup_flags.insert(active);
            }

            let yes = f.b.iconst(Ty::I8, 1);

            f.b.store(Ty::I8, active, yes);
            entry.active = Some(active);
            f.insert_caller_defer(at, caller, entry);
        } else {
            f.defers.push(entry);
        }
    }

    /// The region a backticked statement's cleanup belongs to: its macro's caller's.
    fn caller_cleanup_owner(f: &FnCtx, backtick: bool) -> Option<(usize, usize)> {
        f.macros
            .last()
            .filter(|_| backtick)
            .map(|frame| (frame.defer_depth.position(), frame.caller_cleanup_serial))
    }

    /// The region cleanup written as `defer,scope(target)` belongs to: the outermost one opened
    /// for `target` or the nearest scope around it (the body when there is none). `None` when
    /// that is the innermost region.
    fn scope_cleanup_owner(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        target: &ast::Expr,
    ) -> Result<Option<(usize, usize)>> {
        let target_scope = self.scope_operand(f, scope, target)?;
        let open = self.scope(target_scope).proc_depth == self.scope(scope).proc_depth
            && !matches!(
                self.scope(target_scope).kind,
                ScopeKind::Root | ScopeKind::Module | ScopeKind::File
            )
            && std::iter::once(scope)
                .chain(f.macros.iter().map(|m| m.caller_scope))
                .any(|s| self.scope_within(s, target_scope));

        if !open {
            return err(
                Code::ScopeNotOpen,
                target.span,
                "this scope is not open here: cleanup can only be deferred to a block of this \
                 procedure that encloses the statement or the call of its macro",
            );
        }

        let mut walk = Some(target_scope);
        let region = loop {
            match walk {
                Some(s) => match f.cleanup_region_of(s) {
                    Some(region) => break region,
                    None => walk = self.scope(s).parent,
                },
                None => break 0,
            }
        };

        Ok((region != f.current_cleanup_serial()).then(|| (f.cleanup_end_of(region), region)))
    }

    fn check_block_error_ide(
        &mut self,
        f: &mut FnCtx,
        failed: &mut Option<Box<Diagnostic>>,
        error: Box<Diagnostic>,
    ) -> Result<()> {
        if !self.ed.continues_past_errors() {
            return Err(error);
        }

        // An error in a macro body goes up to the call that expands it, which reports it there
        // (`at_macro_call`): recorded here too, one problem would be two.
        let in_macro_body = f.macros.last().is_some_and(|m| {
            error.span.file == m.body.file
                && m.body.start <= error.span.start
                && error.span.end <= m.body.end
        });

        if !in_macro_body {
            self.ed.error(&error);
        }

        if failed.is_none() {
            *failed = Some(error);
        }

        self.sketch_reopen(f);
        Ok(())
    }

    /// A statement of a block. A sketch goes on past a statement it cannot check, for the
    /// facts of the rest.
    fn check_block_stmt(&mut self, f: &mut FnCtx, scope: ScopeId, stmt: &ast::Stmt) -> Result<()> {
        let outer = self.pr.stmt_span.replace(stmt.span);
        let result = self.check_stmt(f, scope, stmt);

        self.pr.stmt_span = outer;

        match result {
            Err(_) if self.ed.sketching() => {
                self.sketch_reopen(f);
                self.sketch_salvage(f, scope, stmt);
                Ok(())
            }
            result => result,
        }
    }

    /// After a `return` (or a failure that ended the block), give a sketch an unreachable
    /// block to check the rest into.
    fn sketch_reopen(&mut self, f: &mut FnCtx) {
        if f.b.is_terminated() {
            let rest = f.b.new_block();

            f.b.switch_to(rest);
        }
    }

    /// A statement of a sketch failed: check what it did not get to, for the facts, and
    /// declare the names a declaration did not.
    fn sketch_salvage(&mut self, f: &mut FnCtx, scope: ScopeId, stmt: &ast::Stmt) {
        let checked = |c: &Self, e: &ast::Expr| c.ed.sketch_checked(e.span);
        // A condition that has a type was fine: the failure was in a body, which salvaged
        // its own statements.
        let typed = |c: &Self, e: &ast::Expr| c.ed.sketch_typed(e.span);
        let check = |c: &mut Self, f: &mut FnCtx, e: &ast::Expr| {
            if !checked(c, e) {
                let _ = c.check_expr(f, scope, e, None);
            }
        };

        match &stmt.kind {
            S::Decl(decl) => {
                decl.value
                    .get()
                    .into_iter()
                    .chain(decl.extra_values())
                    .for_each(|e| check(self, f, e));
                self.ide_sketch_declare(f, scope, decl);
            }
            S::Expr(e) => check(self, f, e),
            S::Assign {
                lhs,
                rhs,
                ..
            } => lhs.iter().chain(rhs).for_each(|e| check(self, f, e)),
            S::Return {
                values, ..
            } => values.iter().for_each(|a| check(self, f, &a.value)),
            S::If {
                cond,
                then_branch,
                else_branch,
            } if !typed(self, cond) => {
                check(self, f, cond);

                for branch in std::iter::once(then_branch).chain(else_branch) {
                    self.sketch_reopen(f);
                    let _ = self.check_scoped(f, scope, branch);
                }
            }
            S::While(w) if !typed(self, &w.cond) => {
                check(self, f, &w.cond);
                self.sketch_reopen(f);
                let _ = self.check_scoped(f, scope, &w.body);
            }
            _ => {}
        }
    }

    /// The address of the context a `push_context` installs.
    fn push_context_addr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        context: &ast::Expr,
        span: Span,
    ) -> Result<crate::ir::Val> {
        let ctx_ty = self.context_type(span)?;
        let size = self.size_of(ctx_ty, span)?;
        let align = self.align_of(ctx_ty, span)?;

        if matches!(context.kind, E::Context) && f.context_binding().is_none() {
            // `push_context { }` in #c_call code: a fresh default context.
            let addr = f.b.alloca(size, align);

            self.init_default(f, ctx_ty, addr, span)?;

            return Ok(addr);
        }

        // `push_context .{value = 1} { }`: a literal with no type is a `Context`.
        let expected = matches!(
            context.kind,
            E::StructLit {
                ty: None,
                ..
            }
        )
        .then_some(ctx_ty);
        let op = self.check_expr(f, scope, context, expected)?;

        match op.ty() {
            // A context given by value is copied, so what the block changes stays inside it.
            // With none named, the copy is of the current one.
            t if t == ctx_ty => {
                let addr = f.b.alloca(size, align);
                let (_, from) = self.address_of(f, op, span)?;

                f.b.copy(addr, from, size);
                f.lifetime_store(addr, from, ctx_ty, span);
                Ok(addr)
            }
            // A pointer names the context to use.
            t if self.ty.types.pointee(t) == Some(ctx_ty) => Ok(self.rvalue(f, op, span)?.1),
            t => crate::sema::err_help(
                Code::PushContext,
                context.span,
                format!(
                    "push_context needs a Context, found {}",
                    self.ty.types.name(t)
                ),
                "pass a `Context` value or a pointer to one, such as a modified copy of `context`",
            ),
        }
    }

    /// Declare the names of a local constant declaration in `target` (and `scope`).
    pub(super) fn declare_local_consts(
        &mut self,
        target: ScopeId,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
    ) -> Result<()> {
        for (index, name) in decl.names.iter().enumerate() {
            if !decl.backtick {
                self.check_redeclared(target, name.name, name.span, Some(decl))?;
                self.reject_using_redeclaration(target, name.name, name.span)?;
            }

            for s in [target, scope] {
                self.add_entity(
                    s,
                    name.name,
                    name.span,
                    EntityKind::Decl {
                        decl: decl.clone(),
                        index,
                    },
                    false,
                );

                if target == scope {
                    break;
                }
            }
        }

        Ok(())
    }

    /// A `#if` condition inside a body: `#exists(name)` (possibly negated) looks in the
    /// macro's caller, which constant evaluation cannot see.
    fn body_static_condition(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        cond: &ast::Expr,
    ) -> Result<bool> {
        use ast::ExprKind as E;

        match &cond.kind {
            E::Unary(ast::UnOp::Not, inner) if matches!(inner.kind, E::Exists(..)) => {
                Ok(!self.body_static_condition(f, scope, inner)?)
            }
            E::Exists(e, other) if matches!(e.kind, E::Backtick(_)) => {
                let type_only = std::mem::replace(&mut f.type_only, true);
                let other_checked = match other {
                    Some(other) => self.check_expr(f, scope, other, None).map(|_| ()),
                    None => Ok(()),
                };
                let exists = other_checked.is_ok() && self.check_expr(f, scope, e, None).is_ok();

                f.type_only = type_only;
                other_checked?;
                Ok(exists)
            }
            _ => self.eval_static_condition(scope, cond),
        }
    }

    /// A block scope for code written in the source at `covers`. The editor finds the names
    /// visible at a position through the scopes recorded this way, so every scope that holds
    /// declarations someone wrote is made here.
    pub(in crate::sema) fn new_block_scope(&mut self, parent: ScopeId, covers: Span) -> ScopeId {
        let inner = self.new_hidden_scope(parent);

        self.ide_scope_span(inner, covers);
        inner
    }

    /// A block scope with no source of its own: compiler temporaries, baked constants, code
    /// checked again where it is inserted or deferred to.
    pub(in crate::sema) fn new_hidden_scope(&mut self, parent: ScopeId) -> ScopeId {
        let module = self.scope(parent).module;
        self.new_scope(ScopeKind::Block, Some(parent), module, None)
    }

    /// Check a statement in a fresh block scope, running its defers at the end.
    pub(super) fn check_scoped(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::Stmt,
    ) -> Result<()> {
        let inner = self.new_block_scope(scope, stmt.span);
        let depth = f.mark_defers(Some(inner));

        match &stmt.kind {
            S::Block(b) if b.checks_off.adds_to(f.checks_off) => {
                let saved = f.checks_off;

                f.checks_off = saved.with(b.checks_off);
                let result = self.check_block_stmts(f, inner, &b.stmts);

                f.checks_off = saved;
                result?;
            }
            S::Block(b) => self.check_block_stmts(f, inner, &b.stmts)?,
            _ => self.check_stmt(f, inner, stmt)?,
        }

        if !f.b.is_terminated() {
            self.emit_defers(f, depth.position(), stmt.span)?;
            f.lifetime_scope_end(inner, stmt.span);
        }

        f.truncate_defers(depth.position());
        Ok(())
    }

    /// Checks one statement and emits its code into `f`. First records the statement's position (`Inst::Loc`) when it is in the function's own file and the block is still open.
    /// Whether an `ifx` statement is written with block bodies, one of which ends in a statement
    /// that is not an expression (`ifx c { a = 1; } else { a = 2; }`): nothing uses a value, so the
    /// statement runs as an `if`.
    fn ifx_blocks_run_statements(then_value: &ast::Expr, else_value: Option<&ast::Expr>) -> bool {
        let ends_in_statement = |value: &ast::Expr| match &value.kind {
            E::Block(block) => Some(!matches!(
                block.stmts.last().map(|last| &last.kind),
                Some(ast::StmtKind::Expr(_))
            )),
            _ => None,
        };
        let then_ends = ends_in_statement(then_value);
        let else_ends = else_value.map(ends_in_statement);

        then_ends.is_some()
            && else_ends.is_none_or(|ends| ends.is_some())
            && (then_ends == Some(true) || else_ends == Some(Some(true)))
    }

    /// Whether a statement is written with a backtick that reaches the caller of a macro.
    /// (`` `push_context `` has its own error, and a backticked name in an expression too.)
    fn names_a_caller(kind: &S) -> bool {
        match kind {
            S::Decl(decl) => decl.backtick || decl.backtick_names().contains(&true),
            S::Return {
                backtick, ..
            }
            | S::Defer {
                backtick, ..
            } => *backtick,
            S::For(for_) => for_.backticks.contains(&true),
            S::While(while_) => while_.backtick_label,
            _ => false,
        }
    }

    pub fn check_stmt(&mut self, f: &mut FnCtx, scope: ScopeId, stmt: &ast::Stmt) -> Result<()> {
        // A statement checked inside a call (of a macro's body) keeps its own nested calls.
        if self.pr.call_depth > 0 {
            let outer = std::mem::take(&mut self.pr.nested_calls);
            let result = self.check_stmt_here(f, scope, stmt);

            self.pr.nested_calls = outer;

            return result;
        }

        self.check_stmt_here(f, scope, stmt)
    }

    fn check_stmt_here(&mut self, f: &mut FnCtx, scope: ScopeId, stmt: &ast::Stmt) -> Result<()> {
        if f.struct_members.is_some() && !f.macros.is_empty() {
            return self.check_struct_macro_stmt(f, scope, stmt);
        }

        self.check_stmt_kind(f, scope, stmt)
    }

    /// `check_stmt` of a statement that may do anything.
    pub(in crate::sema) fn check_stmt_kind(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::Stmt,
    ) -> Result<()> {
        let span = stmt.span;

        if (span.file == f.file || self.debugs_virtual(span.file) || self.debugs_macro_body(f))
            && !f.b.is_terminated()
        {
            let (line, col) = self.src.sources.get(span.file).line_col(span.start);
            let debug_scope = self.debug_scope(f, scope, line, col);

            f.b.loc(span.file.0, line, col, debug_scope);
        }

        if f.macros.is_empty() && f.backtick_scope.is_none() && Self::names_a_caller(&stmt.kind) {
            return err_help(
                Code::BacktickNames,
                span,
                "backtick names are only valid inside macros",
                "a backtick reaches the caller of a macro: outside a macro, leave it out",
            );
        }

        let result = match &stmt.kind {
            S::Decl(decl) => self.check_local_decl(f, scope, decl),
            S::Case(_) => err(
                Code::ParseCaseOutsideSwitch,
                span,
                "`case` outside of a switch",
            ),
            S::Expr(ast::Expr {
                kind: E::Struct(lit),
                span: lit_span,
                ..
            }) => self.declare_anonymous_aggregate(f, scope, lit, *lit_span),
            S::Expr(value) if matches!(value.kind, E::Enum(_)) => {
                self.check_unnamed_enum(scope, value)
            }
            S::Expr(ast::Expr {
                kind:
                    E::Ifx {
                        cond,
                        then_value: Some(then_value),
                        else_value,
                        is_static: false,
                    },
                ..
            }) if Self::ifx_blocks_run_statements(then_value, else_value.as_deref()) => {
                let branch = |value: &ast::Expr| match &value.kind {
                    E::Block(block) => ast::Stmt {
                        kind: S::Block((**block).clone()),
                        span: value.span,
                        notes: ast::Notes::default(),
                    },
                    _ => unreachable!("ifx_blocks_run_statements checked the branches"),
                };
                let then_branch = branch(then_value);
                let else_branch = else_value.as_deref().map(branch);

                self.check_if(f, scope, cond, &then_branch, else_branch.as_ref())
            }
            // An assignment written as a statement and inserted as code (`#insert #code x = 1;`).
            S::Expr(ast::Expr {
                kind:
                    E::Assign {
                        op,
                        target,
                        value,
                    },
                parens: None,
                ..
            }) => {
                let (target, value) = (
                    std::slice::from_ref(&**target),
                    std::slice::from_ref(&**value),
                );

                self.check_assign(f, scope, *op, target, value, span)
            }
            S::Expr(e) => {
                self.pr.last_call_must = None;
                self.check_expr(f, scope, e, None)?;

                if matches!(e.kind, E::Call { .. }) {
                    self.marks_discarded(e.span);
                    self.check_must_used(e.span, 0)?;
                }

                Ok(())
            }
            S::Assign {
                op,
                lhs,
                rhs,
            } => {
                self.reject_chained_assign(*op, lhs, rhs, span)?;
                let result = self.check_assign(f, scope, *op, lhs, rhs, span);

                self.ide_note_assign(scope, lhs, span);
                result
            }
            S::Block(_) => self.check_scoped(f, scope, stmt),
            S::If {
                cond,
                then_branch,
                else_branch,
            } => {
                if matches!(then_branch.kind, S::Empty) && else_branch.is_none() {
                    return err_help(
                        Code::IfWithoutBody,
                        then_branch.span,
                        "`if` has no body",
                        "write the statement to run, or `{}` to run nothing",
                    );
                }

                self.check_if(f, scope, cond, then_branch, else_branch.as_deref())
            }
            S::Switch(boxed) => {
                let crate::ast::SwitchStmt {
                    value,
                    cases,
                    complete,
                    header,
                } = &**boxed;
                self.check_switch(f, scope, value, cases, *complete, (*header, span))
            }
            S::StaticSwitch(boxed) => {
                let crate::ast::SwitchStmt {
                    value,
                    cases,
                    ..
                } = &**boxed;

                for case in self.static_switch_cases(scope, value, cases)? {
                    let by = (value.span, DeclaredBy::StaticIf);

                    self.check_constants_added(scope, &case.body, by)?;
                    self.check_block_stmts(f, scope, &case.body)?;
                }

                Ok(())
            }
            S::Overlay(_) => err(
                Code::OverlayOnlyAllowed,
                span,
                "`#overlay` is only allowed in a struct body",
            ),
            S::PushContextDefer(defer) => self.check_push_context_defer(f, scope, defer, span),
            S::While(while_) => self.check_while(f, scope, while_),
            S::For(for_) => self.check_for(f, scope, for_, span),
            S::Break(label) => {
                if let Some(l) = label
                    && self.ed.is_live()
                {
                    self.ide_note_label(scope, *l);
                }

                let label = label.map(|l| l.name);

                if self.try_insert_replacement(f, label, |r| &r.break_)? {
                    return Ok(());
                }

                self.check_break(f, label, true, span)
            }
            S::Continue(label) => {
                if let Some(l) = label
                    && self.ed.is_live()
                {
                    self.ide_note_label(scope, *l);
                }

                let label = label.map(|l| l.name);

                if self.try_insert_replacement(f, label, |r| &r.continue_)? {
                    return Ok(());
                }

                self.check_break(f, label, false, span)
            }
            S::Remove(label) => {
                if let Some(l) = label
                    && self.ed.is_live()
                {
                    self.ide_note_label(scope, *l);
                }

                let label = label.map(|l| l.name);

                if self.try_insert_replacement(f, label, |r| &r.remove)? {
                    return Ok(());
                }

                self.check_remove(f, label, span)
            }
            S::Return {
                values,
                backtick,
                ..
            } => {
                let backtick = *backtick || f.caller_code_macros == Some(f.macros.len());

                f.macro_returned |= backtick;
                self.check_return(f, scope, values, backtick, span)
            }
            S::Defer {
                body,
                backtick,
                scope: target,
            } => self.check_defer_stmt(f, scope, body, *backtick, target.as_deref()),
            S::ScopeBind(bind) => self.check_scope_bind(f, scope, bind),
            S::Using(boxed) => {
                let crate::ast::UsingStmt {
                    value,
                    filter,
                } = &**boxed;
                self.check_using(f, scope, value, filter)
            }
            S::PushContext(boxed) => self.check_push_context(f, scope, boxed, span),
            S::StaticIf(boxed) => self.check_static_if_stmt(f, scope, boxed, span),
            S::Insert(boxed) => self.check_insert(f, scope, boxed, span),
            S::Assert(boxed) => self.check_static_assert_stmt(scope, boxed, span),
            S::Run(e) => {
                self.check_expr(f, scope, e, None)?;
                Ok(())
            }
            S::Import(import) => {
                // Unnamed imports are hoisted to the file scope by `check_block_stmts`.
                if let Some(name) = import.name {
                    self.add_entity(
                        scope,
                        name.name,
                        name.span,
                        EntityKind::Import(import.clone()),
                        false,
                    );
                }

                Ok(())
            }
            S::Load {
                path,
                span: load_span,
            } => self.load_from_body(scope, path, *load_span),
            S::AddContext(_) => err(
                Code::AddContext,
                span,
                "#add_context is only allowed at file scope",
            ),
            S::ModuleParameters(_) => crate::sema::err_help(
                Code::ModuleParametersOnlyAllowed,
                span,
                "#module_parameters is only allowed at file scope",
                "move it to the top level of the module file, outside any procedure",
            ),
            S::Through => crate::sema::err_help(
                Code::MisplacedThrough,
                span,
                "`#through` is only allowed as the last statement of a case",
                "write it in the case itself, outside any `if`, block or `#if`",
            ),
            S::Placeholder(_) | S::Scope(_) | S::Place(_) | S::Directive(_) | S::Empty => Ok(()),
        };

        if result.is_ok()
            && !f.type_only
            && !f.b.is_terminated()
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::StatementEnd {
                    span,
                },
            );
        }

        result
    }

    /// `push_context ... defer`: switch the context now and restore it when the scope ends.
    fn check_push_context_defer(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        defer: &crate::ast::PushContextDeferStmt,
        span: Span,
    ) -> Result<()> {
        if defer.backtick && f.macros.is_empty() {
            return crate::sema::err_help(
                Code::PushContext,
                span,
                "a backticked `push_context` applies to a macro's caller, and this is not in a macro",
                "remove the backtick, or write this inside a macro",
            );
        }

        let owner = match &defer.scope {
            Some(target) => self.scope_cleanup_owner(f, scope, target)?,
            None => Self::caller_cleanup_owner(f, defer.backtick),
        };
        let addr = self.push_context_addr(f, scope, &defer.context, span)?;
        let previous = f.lifetime_current_context();
        let saved_slot = f.b.entry_slot(Ty::Ptr, 8, 8, None);
        let saved = previous.unwrap_or_else(|| f.b.iconst(Ty::Ptr, 0));

        f.b.store(Ty::Ptr, saved_slot, saved);
        f.set_context(Some(addr));
        let entry = DeferEntry {
            action: DeferAction::RestoreContext {
                previous,
                saved_slot,
            },
            scope,
            active: None,
            lifetime_site: f.lifetimes.as_ref().and_then(|r| r.source_site),
            caller_scope: None,
        };

        self.register_defer(f, entry, owner);
        Ok(())
    }

    /// `push_context ctx { ... }`: run the body with `ctx` as the context.
    fn check_push_context(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        boxed: &crate::ast::PushContextStmt,
        span: Span,
    ) -> Result<()> {
        let crate::ast::PushContextStmt {
            context,
            body,
            ..
        } = boxed;
        let depth = f.mark_defers(None);
        let addr = self.push_context_addr(f, scope, context, span)?;
        let saved = f.lifetime_current_context();
        let saved_slot = f.b.entry_slot(Ty::Ptr, 8, 8, None);
        let previous = saved.unwrap_or_else(|| f.b.iconst(Ty::Ptr, 0));

        f.b.store(Ty::Ptr, saved_slot, previous);
        f.set_context(Some(addr));
        f.defers.push(DeferEntry {
            action: DeferAction::RestoreContext {
                previous: saved,
                saved_slot,
            },
            active: None,
            lifetime_site: f.lifetimes.as_ref().and_then(|r| r.source_site),
            scope,
            caller_scope: None,
        });
        let result = self.check_scoped(f, scope, body);

        if result.is_ok() && !f.b.is_terminated() {
            self.emit_defers(f, depth.position(), span)?;
        }

        f.truncate_defers(depth.position());
        result
    }

    /// `#if` inside a body: check the branch the condition selects.
    fn check_static_if_stmt(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        boxed: &crate::ast::StaticIfStmt,
        span: Span,
    ) -> Result<()> {
        let crate::ast::StaticIfStmt {
            cond,
            then_branch,
            else_branch,
            ..
        } = boxed;

        if self.ed.sketching() {
            // Which branch a stand-in takes says nothing: a sketch checks both.
            let taken = self.body_static_condition(f, scope, cond).unwrap_or(true);
            let (first, second) = if taken {
                (then_branch, else_branch)
            } else {
                (else_branch, then_branch)
            };
            let _ = self.check_block_stmts(f, scope, first);

            self.sketch_reopen(f);

            return self.check_block_stmts(f, scope, second);
        }

        let taken = self.body_static_condition(f, scope, cond)?;

        f.static_taken.insert(span, taken);

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::StaticChoice {
                    span,
                    taken,
                },
            );
        }

        self.ide_note_branches(boxed, taken);
        let branch = if taken {
            then_branch
        } else {
            else_branch
        };

        self.check_constants_added(scope, branch, (cond.span, DeclaredBy::StaticIf))?;
        self.check_block_stmts(f, scope, branch)
    }

    /// `#assert`: fail the compile when the condition does not hold.
    pub(in crate::sema) fn check_static_assert_stmt(
        &mut self,
        scope: ScopeId,
        boxed: &crate::ast::AssertStmt,
        span: Span,
    ) -> Result<()> {
        let crate::ast::AssertStmt {
            cond,
            message,
            args,
        } = boxed;
        // A sketch's stand-ins meet no condition.
        let holds = self.eval_assert_condition(scope, cond);

        if self.ed.sketching() {
            return Ok(());
        }

        if !holds? {
            let msg = self.assert_message(scope, message.as_ref(), args)?;
            let failure = self.static_assert_failed(cond, span, msg);

            if self.src.import_trace.keeps_going() {
                return Ok(());
            }

            return Err(Box::new(failure));
        }

        Ok(())
    }

    /// The span of a `return` that a deferred statement would run, if it holds one. Procedure
    /// literals inside expressions have returns of their own and are not searched.
    fn return_in_deferred(stmt: &ast::Stmt) -> Option<Span> {
        fn any(stmts: &[ast::Stmt]) -> Option<Span> {
            stmts.iter().find_map(Compiler::return_in_deferred)
        }

        match &stmt.kind {
            S::Return {
                ..
            } => Some(stmt.span),
            S::Block(block) => any(&block.stmts),
            S::PushContext(push) => Self::return_in_deferred(&push.body),
            S::If {
                then_branch,
                else_branch,
                ..
            } => Self::return_in_deferred(then_branch)
                .or_else(|| else_branch.as_deref().and_then(Self::return_in_deferred)),
            S::Switch(switch) | S::StaticSwitch(switch) => {
                switch.cases.iter().find_map(|case| any(&case.body))
            }
            S::While(w) => Self::return_in_deferred(&w.body),
            S::For(f) => Self::return_in_deferred(&f.body),
            S::StaticIf(s) => any(&s.then_branch).or_else(|| any(&s.else_branch)),
            S::Defer {
                body, ..
            } => Self::return_in_deferred(body),
            _ => None,
        }
    }

    /// `defer`: register the statement to run when the scope ends.
    fn check_defer_stmt(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        body: &ast::Stmt,
        backtick: bool,
        target: Option<&ast::Expr>,
    ) -> Result<()> {
        if let Some(ret) = Self::return_in_deferred(body) {
            return err(
                Code::ReturnInDefer,
                ret,
                "`return` is not allowed in a deferred statement",
            );
        }

        if backtick
            && let Some(frame) = f.macros.last()
            && self.binding_scope(scope) != frame.body_scope
        {
            return err_help(
                Code::BacktickDeferNested,
                body.span,
                "a `` `defer `` has to be a statement of the macro's own body",
                "move it out of this block and put the condition inside it, as in `` `defer if wanted done(); ``",
            );
        }

        let owner = match target {
            Some(target) => self.scope_cleanup_owner(f, scope, target)?,
            None => Self::caller_cleanup_owner(f, backtick),
        };
        let entry = DeferEntry {
            action: DeferAction::Statement(body.clone(), self.name_mark(scope)),
            active: None,
            lifetime_site: f.lifetimes.as_ref().and_then(|r| r.source_site),
            scope,
            caller_scope: f
                .macros
                .last()
                .filter(|_| backtick || target.is_some())
                .map(|m| m.caller_scope),
        };

        self.register_defer(f, entry, owner);
        Ok(())
    }

    /// A switch has one `case;`: a second one would leave the first unreachable.
    pub(in crate::sema) fn check_one_default(cases: &[ast::Case]) -> Result<()> {
        let mut defaults = cases
            .iter()
            .filter(|case| case.values.is_empty())
            .map(|case| {
                let start = case.span.start as usize;

                Span::new(case.span.file, start, start + "case".len())
            });
        let (Some(first), Some(second)) = (defaults.next(), defaults.next()) else {
            return Ok(());
        };

        Err(Box::new(
            Diagnostic::new(Code::DuplicateCase, second, "Duplicate case.")
                .with_note(first, "The earlier case is here."),
        ))
    }

    /// The cases of `#if value == { case ...; }` that are compiled, in order: the one whose
    /// value matches (else the default `case;`), then each one a `#through;` runs into.
    pub(in crate::sema) fn static_switch_cases<'a>(
        &mut self,
        scope: ScopeId,
        value: &ast::Expr,
        cases: &'a [ast::Case],
    ) -> Result<&'a [ast::Case]> {
        Self::check_one_default(cases)?;
        let v = self.eval_const(scope, value, None)?;
        let mut default = None;
        let mut matched = None;

        let mut seen: Vec<(Operand, Span)> = Vec::new();

        for (i, case) in cases.iter().enumerate() {
            if case.values.is_empty() {
                default.get_or_insert(i);
                continue;
            }

            for cv in &case.values {
                let c = match self.eval_const(scope, cv, Some(v.ty())) {
                    Ok(c) => c,
                    // A case below the one taken may name what this target does not declare.
                    Err(_) if matched.is_some() => continue,
                    Err(e) => return Err(e),
                };
                let number = |t| self.ty.types.is_integer(t) || self.ty.types.is_float(t);

                if c.ty() != v.ty()
                    && !(number(c.ty()) && number(v.ty()))
                    && self
                        .classify(c.ty(), Facts::value(!c.has_own_type()), v.ty())
                        .is_none()
                {
                    let found = self.ty.types.name(c.ty());
                    let expected = self.ty.types.name(v.ty());

                    return err(
                        Code::TypeMismatch,
                        cv.span,
                        format!("type mismatch: expected `{expected}`, found `{found}`"),
                    );
                }

                if let Some((_, earlier)) = seen.iter().find(|(p, _)| self.const_equal(p, &c)) {
                    return Err(Box::new(
                        Diagnostic::new(Code::DuplicateCase, cv.span, "Duplicate case.")
                            .with_note(*earlier, "The earlier case is here."),
                    ));
                }

                if matched.is_none() && self.const_equal(&v, &c) {
                    matched = Some(i);
                }

                seen.push((c, cv.span));
            }
        }

        let Some(start) = matched.or(default) else {
            return Ok(&[]);
        };
        let end = cases[start..]
            .iter()
            .position(|case| !case.through)
            .map_or(cases.len(), |n| start + n + 1);

        Ok(&cases[start..end])
    }

    /// Add the unnamed (or `using`) `#import`s among `stmts` (and, when `nested`, inside their plain
    /// blocks and control flow, but not `#if` branches) to the module of `file_scope`, once each.
    pub(in crate::sema) fn hoist_body_imports(
        &mut self,
        file_scope: ScopeId,
        stmts: &[ast::Stmt],
        nested: bool,
    ) {
        for stmt in stmts {
            match &stmt.kind {
                // `using Name :: #import` brings the names in like an unnamed import.
                S::Import(import) if import.name.is_none() || import.using.is_some() => {
                    if self.src.hoisted_imports.insert(import.span) {
                        // An anonymous import belongs to the module's import environment,
                        // wherever it is written (as a top-level one does), so the module's
                        // other files see it too. Paths and parameters still resolve from
                        // the file that wrote it.
                        let module = self.scope(file_scope).module;
                        let target = self.ns.modules[module.0 as usize].scope;

                        self.push_import(
                            target,
                            scope::ImportEntry {
                                used: crate::sema::scope::UseFlag::default(),
                                import: import.clone(),
                                module: None,
                                loading: false,
                                failed: None,
                                deferred: None,
                                from_scope: file_scope,
                                filter: import.using.clone().unwrap_or(ast::UsingFilter::None),
                            },
                        );
                    }
                }
                // A named import binds its name in the body only, but its module is loaded
                // with the file's, so the `#add_context`s it brings are in the Context before
                // any body is lowered: a body lowered earlier (`run_case` of `Extensions/Testing`)
                // would otherwise copy a Context without them.
                S::Import(import) => {
                    if self.src.hoisted_imports.insert(import.span) {
                        let module = self.scope(file_scope).module;
                        let target = self.ns.modules[module.0 as usize].scope;

                        self.push_import(
                            target,
                            scope::ImportEntry {
                                used: crate::sema::scope::UseFlag::default(),
                                import: import.clone(),
                                module: None,
                                loading: false,
                                failed: None,
                                deferred: None,
                                from_scope: file_scope,
                                filter: ast::UsingFilter::Only(Vec::new()),
                            },
                        );
                    }
                }
                _ if !nested => {}
                S::Block(block) => self.hoist_body_imports(file_scope, &block.stmts, true),
                S::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    self.hoist_body_imports(file_scope, std::slice::from_ref(then_branch), true);

                    if let Some(e) = else_branch {
                        self.hoist_body_imports(file_scope, std::slice::from_ref(e), true);
                    }
                }
                S::While(w) => {
                    self.hoist_body_imports(file_scope, std::slice::from_ref(&w.body), true);
                }
                S::Defer {
                    body, ..
                } => self.hoist_body_imports(file_scope, std::slice::from_ref(body), true),
                S::For(f) => {
                    self.hoist_body_imports(file_scope, std::slice::from_ref(&f.body), true);
                }
                _ => {}
            }
        }
    }

    pub(in crate::sema) fn file_scope_of(&self, mut scope: ScopeId) -> ScopeId {
        loop {
            let s = self.scope(scope);

            if s.kind == ScopeKind::File {
                return scope;
            }

            match s.parent {
                Some(p) => scope = p,
                None => return scope,
            }
        }
    }
}

/// The target and the value of a plain assignment written as an expression.
fn chain_link(e: &ast::Expr) -> Option<(&ast::Expr, &ast::Expr)> {
    match &e.kind {
        E::Assign {
            op: ast::AssignOp::Assign,
            target,
            value,
        } => Some((target, value)),
        _ => None,
    }
}
