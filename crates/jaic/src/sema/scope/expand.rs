//! Expanding pending declarations and plain static ifs.
use super::model::{EntityKind, EntityState, PendingState, ScopeId};
use crate::diagnostics::Code;
use crate::ide::Directive;
use crate::sema::Epochs;
use crate::sema::namespaces::Expanding;
use crate::sema::{Compiler, HashSet, ModuleId, Result, ast};

/// A procedure-valued declaration can join an overload set.
/// A constant that can join an overload set: a procedure, or an alias of one (`print :: f;`).
pub(crate) fn may_overload(decl: &ast::Decl) -> bool {
    decl_is_proc(decl) || is_alias_decl(decl)
}

/// `name :: other;`, `name :: module.other;`, `name :: #procedure_of_call f(args);` or
/// `name :: #bake_arguments f(a = 1);`: a constant naming another entity, or a procedure made from
/// one, which joins an overload set when that entity is a procedure.
pub(super) fn is_alias_decl(decl: &ast::Decl) -> bool {
    decl.kind == ast::DeclKind::Const
        && decl.ty.is_none()
        && matches!(
            decl.value.get().map(|v| &v.kind),
            Some(
                ast::ExprKind::Ident(_, _)
                    | ast::ExprKind::Member(..)
                    | ast::ExprKind::ProcedureOfCall(_)
                    | ast::ExprKind::Bake { .. }
            )
        )
}

pub(super) fn decl_is_proc(decl: &ast::Decl) -> bool {
    decl.kind == ast::DeclKind::Const && decl.value.is_procedure()
}

/// A condition made of names, literals and operators only.
fn plain_condition(expr: &ast::Expr) -> bool {
    use ast::ExprKind as E;

    match &expr.kind {
        E::Ident(..) | E::Int(..) | E::Bool(_) | E::Str(_) | E::InferredMember(_) | E::Null => true,
        E::Member(base, ..) => plain_condition(base),
        E::Unary(_, a) => plain_condition(a),
        E::Binary(_, a, b) => plain_condition(a) && plain_condition(b),
        _ => false,
    }
}

/// Whether `stmt` is a conditional `expand_plain_ifs` may decide: `#if OS == .MACOS` and
/// `#if OS == { case .MACOS; ... }` alike.
fn is_plain_item(stmt: &ast::Stmt) -> bool {
    match &stmt.kind {
        ast::StmtKind::StaticIf(boxed) => {
            let crate::ast::StaticIfStmt {
                cond, ..
            } = &**boxed;

            plain_condition(cond)
        }
        ast::StmtKind::StaticSwitch(boxed) => {
            let crate::ast::SwitchStmt {
                value,
                cases,
                ..
            } = &**boxed;

            plain_condition(value) && cases.iter().all(|c| c.values.iter().all(plain_condition))
        }
        _ => false,
    }
}

/// How one attempt to expand a pending item went, for `should_wait`.
struct ItemAttempt {
    /// `placeholder_misses`, `in_progress_misses` and `ct.executions` before it.
    misses: u64,
    in_progress: u64,
    executions: u64,
    /// The compile-time code spent its whole budget.
    spent: bool,
    /// Expanded from inside a body being lowered.
    reentrant: bool,
}

/// What a failed item waits for.
enum ItemWait {
    /// A name or `#placeholder` nothing declares yet.
    Declaration,
    /// A constant that is being resolved by the lookup that reached the item.
    Resolution,
    /// A `using,map` mapper that is still running.
    Mapper,
    /// A body that is being lowered.
    Reentrant,
}

impl Compiler {
    /// Whether a failed `result` of expanding an item is not final but waits for something, and
    /// for what. Compile-time code that ran and failed is terminal, and one that spent its budget
    /// fails the same way every time.
    fn should_wait(&self, result: &Result<()>, attempt: &ItemAttempt) -> Option<ItemWait> {
        let Err(e) = result else {
            return None;
        };

        if attempt.spent {
            return None;
        }

        let ran = self.ct.executions != attempt.executions;
        let in_progress = self.epochs.in_progress_misses != attempt.in_progress;

        if !ran && self.epochs.waits_for_placeholder(attempt.misses) {
            return Some(ItemWait::Declaration);
        }

        // A name nothing declares yet may be added by a metaprogram (`add_build_string` after
        // `TYPECHECKED_ALL_WE_CAN`): the item waits until `finish_program`, which reports the
        // name when no more code can arrive.
        if !ran && !self.epochs.placeholders_final && e.code == Code::UnknownIdentifier {
            return Some(ItemWait::Declaration);
        }

        if !ran
            && in_progress
            && e.code == Code::CircularDependency
            && self
                .ns
                .entities
                .iter()
                .any(|e| matches!(e.state, EntityState::Resolving))
        {
            return Some(ItemWait::Resolution);
        }

        if self.epochs.mapping_imports > 0 && in_progress {
            return Some(ItemWait::Mapper);
        }

        (attempt.reentrant && !ran && in_progress).then_some(ItemWait::Reentrant)
    }
}

impl Compiler {
    /// Runs `f`, which expands the conditional item of `scope` that sits at `order`: what it
    /// declares takes the item's place among the declarations around it.
    fn expanding<T>(
        &mut self,
        order: u32,
        scope: ScopeId,
        file_scope: ScopeId,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.ns.expanding.replace(Expanding {
            order,
            scope,
            file_scope,
            statement: false,
        });
        let out = f(self);

        self.ns.expanding = saved;
        out
    }

    /// Expand pending conditional items of a scope (each at most once).
    pub fn expand_pending(&mut self, scope: ScopeId) -> Result<()> {
        // Readiness probes may resolve existing bindings, but must not drain
        // dependencies whose failures the probe treats as "not ready yet".
        if self.epochs.lookup_without_expansion {
            return Ok(());
        }

        let s = self.scope(scope);
        let done = s.pending_done;
        let mut i = s.finished_items();

        while s
            .pending
            .get(i)
            .is_some_and(|p| p.state == PendingState::Done)
        {
            crate::stats::PENDING_ITEMS_PASSED.bump();
            i += 1;
        }

        if i > 0 {
            self.scope_mut(scope).pending_index().cleared = i;
        }

        if i != done {
            self.scope_mut(scope).pending_done = i;
            self.pending_caught_up(scope);
        }

        while i < self.scope(scope).pending.len() {
            // Items expand in source order: a re-entrant expansion (from inside an
            // item's own condition or lookup) must not run later items early. A later plain
            // `#if` only reads names, so it can go ahead once those are declared: an item
            // that runs compile-time code can need what a file added after it declares.
            if self.scope(scope).pending[i].state == PendingState::Expanding {
                self.expand_plain_ifs(scope)?;
                return self.expand_namespace_usings(scope);
            }

            if self.scope(scope).pending[i].state == PendingState::Waiting {
                // Nothing it could read is new since it failed: it would fail again, and
                // the items after it still wait their turn.
                if self.scope(scope).pending[i].stalled_at
                    == Some(self.epochs.declaration_generation)
                    && !self.epochs.placeholders_final
                    && !self.epochs.exists_decided
                {
                    let missed = self.scope(scope).pending[i].stalled_misses;

                    self.epochs.placeholder_misses += missed;

                    return Ok(());
                }

                crate::stats::PENDING_EXPANSIONS.bump();
                self.scope_mut(scope).pending[i].state = PendingState::Expanding;
                self.scope_mut(scope).pending[i].blocked = None;
                self.scope_mut(scope).pending[i].stalled_at = None;
                let stmt = self.scope(scope).pending[i].stmt.clone();
                let exported = self.scope(scope).pending[i].exported;
                let file_scope = self.scope(scope).pending[i].file_scope;
                // Compile-time code run from inside a body that is being lowered
                // (a lookup reached this scope) cannot call procedures that are
                // themselves mid-lowering. Put the item back and retry it later.
                let reentrant = !self.epochs.retrying_pending
                    && (self.epochs.resolving_depth > 0 || self.pr.lowering_depth > 0);
                let misses = self.epochs.placeholder_misses;
                let executions = self.ct.executions;
                let budget_traps = self.ct.interp.budget_traps;
                let in_progress = self.epochs.in_progress_misses;
                let order = self.scope(scope).pending[i].order;
                let nesting = self.scope(scope).pending[i].code_insert_depth;
                let item = Directive::Item(scope, i as u32);
                let outer_nesting = std::mem::replace(&mut self.code_insert_depth, nesting);

                self.epochs.expanding.push(self.scope(scope).module);
                let result = self.expanding(order, scope, file_scope, |c| {
                    c.ide_in_directive(item, |c| {
                        c.expand_pending_item(scope, file_scope, &stmt, exported)
                    })
                });

                self.epochs.expanding.pop();
                self.code_insert_depth = outer_nesting;
                // Retry only unresolved semantic work. A generator that executed
                // and failed is terminal, even while its enclosing body is lowering.
                // Compile-time code that spent its whole budget fails the same way every time.
                let attempt = ItemAttempt {
                    misses,
                    in_progress,
                    executions,
                    spent: self.ct.interp.budget_traps != budget_traps,
                    reentrant,
                };

                if let Some(wait) = self.should_wait(&result, &attempt) {
                    let stalled = self.epochs.declaration_generation;
                    let stalled_misses = self.epochs.placeholder_misses - misses;
                    let item = &mut self.scope_mut(scope).pending[i];

                    item.state = PendingState::Waiting;

                    match wait {
                        // Nothing it could read is new until a declaration appears.
                        ItemWait::Declaration => {
                            item.stalled_at = Some(stalled);
                            item.stalled_misses = stalled_misses;
                            // What a lookup of a name it would declare reports (`waiting_on`).
                            item.blocked = result.err();
                        }
                        // A constant still being resolved is part of the lookup that brought us
                        // here: the item is tried again once it is done.
                        ItemWait::Resolution => {
                            item.blocked = result.err();
                            self.epochs.items_blocked = true;
                        }
                        // A `using,map` mapper still running; the next lookup tries again.
                        ItemWait::Mapper => {}
                        // The body being lowered cannot call what is mid-lowering: the item is
                        // put back and its error kept for later.
                        ItemWait::Reentrant => {
                            self.ns.deferred_pending.push(scope);

                            if let Err(e) = result {
                                self.diag.deferred_errors.push(e);
                            }
                        }
                    }

                    return Ok(());
                }

                self.scope_mut(scope).pending[i].state = PendingState::Done;

                if self.scope(scope).finished_items() == i {
                    self.scope_mut(scope).pending_index().cleared = i + 1;
                }

                result?;
            }

            i += 1;
        }

        Ok(())
    }

    /// Expand a scope's `using Name;` items that name a module import, ahead of items that run
    /// compile-time code: bringing in a module's names reads no variable, and a global being
    /// sized by an earlier item can spell those names in its types.
    fn expand_namespace_usings(&mut self, scope: ScopeId) -> Result<()> {
        self.index_pending_items(scope);

        let finished = self.scope(scope).finished_items();
        let first = self
            .scope(scope)
            .using_items()
            .partition_point(|&i| i < finished);

        for at in first..self.scope(scope).using_items().len() {
            let i = self.scope(scope).using_items()[at];
            let item = &self.scope(scope).pending[i];

            if item.state != PendingState::Waiting {
                crate::stats::PENDING_ITEMS_PASSED.bump();

                continue;
            }

            let ast::StmtKind::Using(using) = &item.stmt.kind else {
                continue;
            };
            let ast::ExprKind::Ident(name, _) = using.value.kind else {
                continue;
            };
            let (stmt, exported, file_scope) = (item.stmt.clone(), item.exported, item.file_scope);
            let saved = std::mem::replace(&mut self.epochs.lookup_without_expansion, true);
            let named = self.lookup(file_scope, name);

            self.epochs.lookup_without_expansion = saved;
            let names_import = named.is_ok_and(|ids| {
                ids.first().is_some_and(|&id| {
                    matches!(self.ns.entities[id.0 as usize].kind, EntityKind::Import(_))
                })
            });

            if !names_import {
                continue;
            }

            self.scope_mut(scope).pending[i].state = PendingState::Expanding;
            let order = self.scope(scope).pending[i].order;
            let item = Directive::Item(scope, i as u32);
            let result = self.expanding(order, scope, file_scope, |c| {
                c.ide_in_directive(item, |c| {
                    c.expand_pending_item(scope, file_scope, &stmt, exported)
                })
            });

            self.scope_mut(scope).pending[i].state = if result.is_ok() {
                PendingState::Done
            } else {
                PendingState::Waiting
            };
        }

        Ok(())
    }

    /// Expand a scope's `#if` items whose conditions are plain constant expressions (no
    /// calls, no `#run`), ahead of items that run compile-time code. `expand_all` does
    /// this for every scope first, so a module's `#if FLAG #load "x.jai"` (and the
    /// `#add_context` in it) is in before any `#run` lays out the Context.
    pub fn expand_plain_ifs(&mut self, scope: ScopeId) -> Result<()> {
        // A constant reached by a readiness probe can re-enter expansion.
        // Committing pending declarations still belongs to the outer pass.
        if self.epochs.lookup_without_expansion {
            return Ok(());
        }

        self.index_pending_items(scope);

        let finished = self.scope(scope).finished_items();
        let first = self
            .scope(scope)
            .plain_items()
            .partition_point(|&i| i < finished);

        let mut expanded = false;

        for at in first..self.scope(scope).plain_items().len() {
            let i = self.scope(scope).plain_items()[at];

            if self.scope(scope).pending[i].state != PendingState::Waiting {
                if self.scope(scope).pending[i].state == PendingState::Done {
                    crate::stats::PENDING_ITEMS_PASSED.bump();
                }

                continue;
            }

            crate::stats::PLAIN_IF_CHECKS.bump();

            self.scope_mut(scope).pending[i].state = PendingState::Expanding;
            let item = &self.scope(scope).pending[i];
            let (stmt, exported, file_scope) = (item.stmt.clone(), item.exported, item.file_scope);
            // The condition must resolve from what is already declared; if it needs a name that
            // another pending item declares, the item waits for the ordinary lazy expansion.
            let saved = std::mem::replace(&mut self.epochs.lookup_without_expansion, true);
            let item = Directive::Item(scope, i as u32);
            let branch =
                self.ide_in_directive(item, |c| c.select_plain_branch(scope, file_scope, &stmt));
            let ready = branch.is_some();

            self.epochs.lookup_without_expansion = saved;
            let misses = self.epochs.placeholder_misses;
            let result = if let Some(branch) = branch {
                // Commit the selection already made without draining unrelated
                // pending items. Declaration itself resumes ordinary lookup.
                let vis = if exported {
                    ast::ScopeKind::Export
                } else if scope == file_scope {
                    ast::ScopeKind::File
                } else {
                    ast::ScopeKind::Module
                };

                let order = self.scope(scope).pending[i].order;

                self.expanding(order, scope, file_scope, |c| {
                    c.ide_in_directive(item, |c| c.declare_stmts(scope, file_scope, &branch, vis))
                })
                .map(|_| ())
            } else {
                Ok(())
            };

            if !ready || (result.is_err() && self.epochs.waits_for_placeholder(misses)) {
                self.scope_mut(scope).pending[i].state = PendingState::Waiting;
                continue;
            }

            self.scope_mut(scope).pending[i].state = PendingState::Done;
            expanded = true;
            result?;
        }

        // What an expansion declared can be a conditional of its own (`#if true { #if c {...} }`)
        // or what an earlier waiting conditional needs: go over the plain items again.
        if expanded {
            return self.expand_plain_ifs(scope);
        }

        Ok(())
    }

    /// Classify the items added to `scope` since the last call, so a pass over its plain conditionals
    /// or its `using` items looks at no others.
    fn index_pending_items(&mut self, scope: ScopeId) {
        let from = self.scope(scope).index.as_ref().map_or(0, |i| i.scanned);
        let end = self.scope(scope).pending.len();

        if from == end {
            return;
        }

        let pending = &self.scope(scope).pending;
        let plain: Vec<usize> = (from..end)
            .filter(|&i| is_plain_item(&pending[i].stmt))
            .collect();
        let usings: Vec<usize> = (from..end)
            .filter(|&i| matches!(pending[i].stmt.kind, ast::StmtKind::Using(_)))
            .collect();
        let index = self.scope_mut(scope).pending_index();

        index.plain_items.extend(plain);
        index.using_items.extend(usings);
        index.scanned = end;
    }

    /// Select a plain conditional once, using only already declared names.
    /// Failure leaves it for ordinary expansion, which reports real errors.
    fn select_plain_branch(
        &mut self,
        scope: ScopeId,
        file_scope: ScopeId,
        stmt: &ast::Stmt,
    ) -> Option<Vec<ast::Stmt>> {
        let eval_scope = crate::sema::modules::file_scope_for_eval(self, scope, file_scope);

        match &stmt.kind {
            ast::StmtKind::StaticIf(boxed) => {
                let ast::StaticIfStmt {
                    cond,
                    then_branch,
                    else_branch,
                    ..
                } = &**boxed;
                let taken = self.eval_static_condition(eval_scope, cond).ok()?;
                let branch = if taken {
                    then_branch
                } else {
                    else_branch
                };

                self.ide_note_branches(boxed, taken);
                Some(branch.clone())
            }
            ast::StmtKind::StaticSwitch(boxed) => {
                let ast::SwitchStmt {
                    value,
                    cases,
                    ..
                } = &**boxed;

                Some(
                    self.static_switch_cases(eval_scope, value, cases)
                        .ok()?
                        .iter()
                        .flat_map(|case| case.body.iter().cloned())
                        .collect(),
                )
            }
            _ => None,
        }
    }
}

/// Does `stmt` bring in what the `Context` type may be made of: an `#add_context`, or a file or
/// module that can hold one?
fn brings_context_members(stmt: &ast::Stmt) -> bool {
    let any = |stmts: &[ast::Stmt]| stmts.iter().any(brings_context_members);

    match &stmt.kind {
        ast::StmtKind::AddContext(_)
        | ast::StmtKind::Load {
            ..
        }
        | ast::StmtKind::Import(_) => true,
        ast::StmtKind::StaticIf(boxed) => any(&boxed.then_branch) || any(&boxed.else_branch),
        ast::StmtKind::StaticSwitch(boxed) => boxed.cases.iter().any(|case| any(&case.body)),
        _ => false,
    }
}

impl Compiler {
    /// Whether an expansion of every scope that is itself part of expanding an item (that item's
    /// compile-time code wants the `Context` type) is to leave `scope`'s items for later: a
    /// module it imports, directly or not, is still expanding its own, so they may name what is
    /// not declared yet. They run when a name of `scope` is looked up, or in the pass that
    /// called this one. Items are left alone only if the `Context` cannot depend on them.
    pub(in crate::sema) fn waits_for_expansion(&self, scope: ScopeId) -> bool {
        if self.epochs.expanding.is_empty() {
            return false;
        }

        let s = self.scope(scope);
        let unfinished = &s.pending[s.pending_done..];

        // Nothing to leave for later, or what the `Context` may be made of.
        if unfinished.is_empty()
            || unfinished
                .iter()
                .any(|item| item.state != PendingState::Done && brings_context_members(&item.stmt))
        {
            return false;
        }

        // The scope's own module counts: what a module's `#insert` declares is as missing from
        // the items of its other file scopes.
        let mut seen: HashSet<ModuleId> = HashSet::default();
        let mut queue = vec![s.module];

        while let Some(module) = queue.pop() {
            if self.epochs.expanding.contains(&module) {
                return true;
            }

            for &imported in &self.ns.modules[module.0 as usize].imported {
                if seen.insert(imported) {
                    queue.push(imported);
                }
            }
        }

        false
    }
}

/// Does a conditional item declare `name` in either branch?
fn declares_name(stmt: &ast::Stmt, name: crate::sema::Sym) -> bool {
    match &stmt.kind {
        ast::StmtKind::Decl(decl) => decl.names.iter().any(|n| n.name == name),
        ast::StmtKind::StaticIf(boxed) => boxed
            .then_branch
            .iter()
            .chain(&boxed.else_branch)
            .any(|stmt| declares_name(stmt, name)),
        _ => false,
    }
}

impl Compiler {
    /// The cycle that keeps `name` from being found: a conditional in a scope visible from `scope`,
    /// or in a module it imports, declares the name in a branch, and its condition reads a
    /// constant that is still being computed, which is what asked for the name.
    pub(in crate::sema) fn blocked_declaration(
        &mut self,
        scope: ScopeId,
        name: crate::sema::Sym,
    ) -> Option<Box<crate::diagnostics::Diagnostic>> {
        // Almost no program blocks an item, and a program of many files has hundreds of imports
        // to walk here for each name that is not found.
        if !self.epochs.items_blocked {
            return None;
        }

        let mut scopes = Vec::new();
        let mut current = Some(scope);

        while let Some(sid) = current {
            let s = self.scope(sid);

            scopes.push(sid);
            scopes.extend(
                s.imports
                    .iter()
                    .filter_map(|entry| entry.module)
                    .chain(s.usings.iter().filter_map(|entry| match entry {
                        super::model::UsingEntry::Module(module, _) => Some(*module),
                        _ => None,
                    }))
                    .map(|module| self.ns.modules[module.0 as usize].scope),
            );
            current = s.parent;
        }

        for sid in scopes {
            let s = self.scope(sid);
            let blocked = s.pending[s.pending_done..].iter().find_map(|item| {
                (item.state == PendingState::Waiting && declares_name(&item.stmt, name))
                    .then_some(item.blocked.as_ref())
                    .flatten()
                    .filter(|e| e.code == Code::CircularDependency)
            });
            let Some(blocked) = blocked else {
                continue;
            };
            let mut error = blocked.clone();

            error.code = Code::CircularDependency;
            error.message = format!(
                "circular dependency while resolving `{name}`: it is declared under an `#if` whose condition needs a constant that is still being computed ({})",
                blocked.message
            );
            self.epochs.in_progress_misses += 1;

            return Some(error);
        }

        None
    }
}

impl Compiler {
    /// Why an item that would declare `name` in a scope around `scope` has not expanded yet:
    /// the failure it waits to get past.
    pub(in crate::sema) fn waiting_on(
        &self,
        scope: ScopeId,
        name: crate::sema::Sym,
    ) -> Option<&crate::diagnostics::Diagnostic> {
        std::iter::successors(Some(scope), |&sid| self.scope(sid).parent).find_map(|sid| {
            let s = self.scope(sid);

            s.pending[s.pending_done..]
                .iter()
                .filter(|item| {
                    item.state == PendingState::Waiting && declares_name(&item.stmt, name)
                })
                .find_map(|item| item.blocked.as_deref())
        })
    }
}

impl Epochs {
    /// Is `error` a name nothing declares that a metaprogram may still add? What needs it waits
    /// for the metaprogram, and `finish_program` reports the name once no more code can arrive.
    pub(in crate::sema) fn waits_for_name(&self, error: &crate::diagnostics::Diagnostic) -> bool {
        error.code == Code::UnknownIdentifier && self.code_may_arrive && !self.placeholders_final
    }

    /// Did an item's failed expansion reach an undefined `#placeholder` (since `before`)?
    pub(in crate::sema) fn waits_for_placeholder(&self, before: u64) -> bool {
        !self.placeholders_final && self.placeholder_misses != before
    }
}
