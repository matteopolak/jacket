//! Exporting blocks, statements and switches.
use std::sync::Arc;

use super::SHIFT_MARKED_AS_LOGICAL;
use super::constants::node;
use super::flags::{
    decl_flags, for_flags, ident_flags, if_flags, push_context_flags, run_flags, static_if_flags,
};
use super::{Exporter, assign_op};
use crate::builtin_keys::SyntaxKey;
use crate::records::{FieldRef, RecordTag};
use crate::sema::{Span, Sym, ast};

impl Exporter<'_> {
    /// An assignment as a binary-operator record; it has the type of the (first) place it writes.
    pub(super) fn assign_record(
        &mut self,
        op: ast::AssignOp,
        lhs: &[ast::Expr],
        rhs: &[ast::Expr],
        span: Span,
    ) -> i64 {
        let places = lhs.iter().map(|e| self.expr(e)).collect::<Vec<_>>();
        let l = self.node_list(&places, span);
        let r = self.comma_values(rhs, span);
        let mut rec = self.node(RecordTag::CodeBinaryOperator, node::BINARY_OPERATOR, span);

        rec.int("operator_type", assign_op(op))
            .ptr("left", l)
            .ptr("right", r);

        if op == ast::AssignOp::Op(ast::BinOp::ShrLogical) {
            rec.int("flags", SHIFT_MARKED_AS_LOGICAL);
        }

        if let Some(FieldRef::Ref(ty)) = places.first().and_then(|&p| self.r.field(p, "type")) {
            rec.ptr("type", ty);
        }

        self.add(rec)
    }

    pub(super) fn block(&mut self, stmts: &[ast::Stmt], block_type: i64, span: Span) -> i64 {
        let locals = self.locals.len();
        let id = self.block_inner(&[], stmts, block_type, span);

        self.locals.truncate(locals);
        id
    }

    /// A block whose statements are the records `prefix` followed by `stmts`.
    pub(super) fn block_after(
        &mut self,
        prefix: &[i64],
        stmts: &[ast::Stmt],
        block_type: i64,
        span: Span,
    ) -> i64 {
        let locals = self.locals.len();
        let id = self.block_inner(prefix, stmts, block_type, span);

        self.locals.truncate(locals);
        id
    }

    fn block_inner(
        &mut self,
        prefix: &[i64],
        stmts: &[ast::Stmt],
        block_type: i64,
        span: Span,
    ) -> i64 {
        let mark = self.open_blocks.len();
        let mut statements = prefix.to_vec();
        let mut members = Vec::new();
        let imported = if block_type == 2 {
            std::mem::take(&mut self.imported_members)
        } else {
            Vec::new()
        };

        for (at, s) in stmts.iter().enumerate() {
            // `push_context,defer_pop`: the context stays pushed for the rest of the scope,
            // which is the statement's block.
            let mut rest_taken = false;
            let id = match &s.kind {
                ast::StmtKind::PushContextDefer(defer) => {
                    rest_taken = true;
                    Some(self.push_context_defer(defer, s.span, &stmts[at + 1..]))
                }
                _ => self.stmt(s),
            };
            let Some(id) = id else {
                continue;
            };

            if let ast::StmtKind::Decl(d) = &s.kind {
                // A block's members are declarations: each name of `a, b := f()`.
                if d.names.len() > 1 {
                    members.append(&mut self.compound_members);
                } else {
                    members.push(id);
                }
            }

            statements.push(id);

            if rest_taken {
                break;
            }
        }

        // What `using` brings into a struct is a member too, marked as imported.
        for (name, at) in imported {
            let mut decl = self.node(RecordTag::CodeDeclaration, node::DECLARATION, at);

            decl.str("name", name.as_str().as_bytes())
                .int("flags", decl_flags::IS_IMPORTED);
            members.push(self.add(decl));
        }

        let mut rec = self.node(RecordTag::CodeBlock, node::BLOCK, span);

        rec.int("block_type", block_type)
            .refs("members", members)
            .refs("statements", statements);
        let id = self.add(rec);

        self.adopt_blocks(mark, id);
        id
    }

    /// The declaration of the name a `while name := cond` binds to its condition.
    fn bound_condition(&mut self, name: ast::Ident, condition: i64) -> i64 {
        let ty = match self.r.field(condition, "type") {
            Some(FieldRef::Ref(ty)) => ty,
            _ => 0,
        };
        let mut rec = self.node(RecordTag::CodeDeclaration, node::DECLARATION, name.span);

        rec.str("name", name.name.as_str().as_bytes())
            .ptr("type", ty)
            .ptr("expression", condition);
        self.add(rec)
    }

    /// A `push_context,defer_pop` statement; its block holds `rest`, the statements of the
    /// scope after it, which the caller then leaves out of its own list.
    fn push_context_defer(
        &mut self,
        defer: &ast::PushContextDeferStmt,
        span: Span,
        rest: &[ast::Stmt],
    ) -> i64 {
        let context = self.expr(&defer.context);
        let scope = self.opt_expr(defer.scope.as_ref());
        let block = self.block(rest, 1, span);
        let mut rec = self.node(RecordTag::CodePushContext, node::PUSH_CONTEXT, span);

        rec.ptr("to_push", context)
            .ptr(SyntaxKey::OriginalContext, context)
            .int(SyntaxKey::ContextBare, i64::from(defer.bare))
            .ptr("block", block)
            .int(
                "push_context_flags",
                push_context_flags::DEFER_POP
                    | (i64::from(defer.backtick) * push_context_flags::IS_BACKTICKED),
            )
            .ptr(SyntaxKey::Scope, scope);
        self.add(rec)
    }

    /// A statement as a block (branches and loop bodies).
    fn stmt_block(&mut self, s: &ast::Stmt) -> i64 {
        match &s.kind {
            ast::StmtKind::Block(b) => self.syntax_block(b),
            _ => self.block(std::slice::from_ref(s), 1, s.span),
        }
    }

    pub(super) fn stmt(&mut self, s: &ast::Stmt) -> Option<i64> {
        use ast::StmtKind as S;
        let span = s.span;
        let id = match &s.kind {
            S::Assign {
                ..
            }
            | S::Block(..)
            | S::If {
                ..
            }
            | S::Switch(..)
            | S::StaticSwitch(..)
            | S::StaticIf(..)
            | S::While(..)
            | S::For(..)
            | S::Break(..)
            | S::Continue(..)
            | S::Remove(..)
            | S::Return {
                ..
            }
            | S::Defer {
                ..
            }
            | S::Case(..) => self.stmt_control(s),
            S::Using(..)
            | S::PushContextDefer(..)
            | S::PushContext(..)
            | S::Insert(..)
            | S::Run(..)
            | S::Assert(..) => self.stmt_context(s),
            S::Import(..)
            | S::Scope(..)
            | S::Through
            | S::Load {
                ..
            }
            | S::Place(..)
            | S::Overlay(..)
            | S::AddContext(..)
            | S::ModuleParameters(..)
            | S::Placeholder(..)
            | S::ScopeBind(..)
            | S::Directive(..) => self.stmt_module(s),
            S::Decl(d) => self.local_decl(d),
            S::Expr(e) => self.expr(e),
            S::Empty => return None,
        };

        if !s.notes.is_empty() {
            let notes = self.notes(&s.notes.iter().collect::<Vec<_>>());
            let notes = self.node_list(&notes, span);

            self.r
                .get_mut(id)
                .unwrap()
                .ptr(SyntaxKey::StatementNotes, notes);
        }

        Some(id)
    }

    fn stmt_control(&mut self, s: &ast::Stmt) -> i64 {
        use ast::StmtKind as S;
        let span = s.span;

        match &s.kind {
            S::Assign {
                op,
                lhs,
                rhs,
            } => self.assign_record(*op, lhs, rhs, span),
            S::Block(b) => self.syntax_block(b),
            S::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let cond = self.expr(cond);
                let then_block = self.stmt_block(then_branch);
                let else_block = else_branch.as_deref().map_or(0, |b| self.stmt_block(b));
                let mut rec = self.node(RecordTag::CodeIf, node::IF, span);

                rec.ptr("condition", cond)
                    .ptr("then_block", then_block)
                    .ptr("else_block", else_block);
                self.add(rec)
            }
            S::Switch(boxed) => {
                let crate::ast::SwitchStmt {
                    value,
                    cases,
                    complete,
                    ..
                } = &**boxed;
                let flags = if_flags::IS_SWITCH_STATEMENT
                    | (i64::from(*complete) * if_flags::MARKED_AS_COMPLETE);

                self.switch(value, cases, flags, span)
            }
            S::StaticSwitch(boxed) => {
                let crate::ast::SwitchStmt {
                    value,
                    cases,
                    ..
                } = &**boxed;
                let scope = self.scope;
                let accepted = self.c.as_deref_mut().and_then(|c| {
                    let case = c.static_switch_cases(scope, value, cases).ok()?.first()?;
                    cases.iter().position(|it| std::ptr::eq(it, case))
                });

                let flags = if_flags::IS_SWITCH_STATEMENT | if_flags::IS_STATIC;

                self.switch_accepting(value, cases, flags, accepted, span)
            }
            S::StaticIf(boxed) => {
                let crate::ast::StaticIfStmt {
                    cond,
                    then_branch,
                    else_branch,
                    then_braces,
                    else_braces,
                    ..
                } = &**boxed;
                // A branch's block runs over its braces; without them, over its statement.
                let written = |braces: &Option<Span>, branch: &[ast::Stmt]| {
                    braces.unwrap_or_else(|| {
                        branch
                            .first()
                            .zip(branch.last())
                            .map_or(span, |(first, last)| first.span.to(last.span))
                    })
                };
                // Which branch the compiler took, where the condition is known here (it is in
                // a procedure or a polymorph instance: `#if async` with `async` baked in).
                let scope = self.scope;
                let taken = self
                    .c
                    .as_deref_mut()
                    .and_then(|c| c.eval_static_condition(scope, cond).ok());
                // The condition is evaluated whole, which leaves the operands of `||` and `&&`
                // with no recorded type: they are checked here for theirs.
                let in_default = std::mem::replace(&mut self.in_default, true);
                let cond = self.expr(cond);

                self.in_default = in_default;
                // The branch not taken was never checked: it stays in the tree but not among
                // the body's subexpressions, whose nodes all have types.
                let start = self.sub.len();
                let then_block = self.block(then_branch, 1, written(then_braces, then_branch));

                if taken == Some(false) {
                    self.sub.truncate(start);
                }

                let start = self.sub.len();
                let else_block = self.block(else_branch, 1, written(else_braces, else_branch));

                if taken == Some(true) {
                    self.sub.truncate(start);
                }

                let mut rec = self.node(RecordTag::CodeIf, node::IF, span);

                rec.ptr("condition", cond)
                    .ptr("then_block", then_block)
                    .ptr("else_block", else_block)
                    .int("if_flags", if_flags::IS_STATIC);

                if taken == Some(true) {
                    rec.int("static_if_flags", static_if_flags::EVALUATED_AS_TRUE);
                }

                self.add(rec)
            }
            S::While(boxed) => {
                let crate::ast::WhileStmt {
                    cond,
                    body,
                    label,
                    bind_label,
                    backtick_label,
                } = &**boxed;
                let mut cond = self.expr(cond);
                let locals = self.locals.len();

                // `while name := cond`: the condition is a declaration of `name`, which the
                // body sees.
                if let Some(label) = label.filter(|_| *bind_label) {
                    cond = self.bound_condition(label, cond);
                    self.locals.push((label.name, cond));
                }

                let block = self.stmt_block(body);

                self.locals.truncate(locals);
                let mut rec = self.node(RecordTag::CodeWhile, node::WHILE, span);

                rec.ptr("condition", cond).ptr("block", block);

                if let Some(label) = label {
                    rec.str(SyntaxKey::Label, label.name.as_str().as_bytes())
                        .int(SyntaxKey::BindLabel, i64::from(*bind_label))
                        .int(SyntaxKey::BacktickLabel, i64::from(*backtick_label));
                }

                self.add(rec)
            }
            S::For(f) => {
                let (a, b) = match &f.over {
                    ast::ForOver::Range(a, b) => (self.expr(a), self.expr(b)),
                    ast::ForOver::Collection(c) => (self.expr(c), 0),
                };
                // The declarations of the loop's variables, which the typechecked loop names.
                let variable = |this: &mut Self, index: usize, name: Sym, at: Span| {
                    let ty = this.declared(f.id, index).map(|declared| declared.ty);
                    let ty = this.node_type(ty);
                    let mut decl = this.node(RecordTag::CodeDeclaration, node::DECLARATION, at);

                    decl.str("name", name.as_str().as_bytes())
                        .ptr("type", ty)
                        .int("flags", decl_flags::IS_ITERATOR);
                    this.add(decl)
                };
                let it_decl = variable(
                    self,
                    0,
                    f.it.map_or_else(|| Sym::intern("it"), |i| i.name),
                    f.it.map_or(span, |i| i.span),
                );
                let index_decl = variable(
                    self,
                    1,
                    f.index.map_or_else(|| Sym::intern("it_index"), |i| i.name),
                    f.index.map_or(span, |i| i.span),
                );
                // They are locals of the body, not names of the enclosing scope.
                let locals = self.locals.len();

                for (name, default, decl) in
                    [(f.it, "it", it_decl), (f.index, "it_index", index_decl)]
                {
                    let name = name.map_or_else(|| Sym::intern(default), |i| i.name);

                    self.locals.push((name, decl));
                }

                // A loop with no names written still has its `it` and `it_index` idents: a
                // metaprogram reads and moves them like written ones.
                let it = match f.it {
                    Some(i) => self.ident(i.name, None, i.span),
                    None => self.ident(Sym::intern("it"), None, span),
                };
                let index = match f.index {
                    Some(i) => self.ident(i.name, None, i.span),
                    None => self.ident(Sym::intern("it_index"), None, span),
                };

                for (id, _) in [it, index]
                    .into_iter()
                    .zip(f.backticks)
                    .filter(|&(id, backtick)| id != 0 && backtick)
                {
                    self.r
                        .get_mut(id)
                        .unwrap()
                        .int("flags", ident_flags::HAS_SCOPE_MODIFIER);
                }

                let pointer = self.opt_expr(f.pointer_if.as_ref());
                let reverse = self.opt_expr(f.reverse_if.as_ref());
                let block = self.stmt_block(&f.body);

                self.locals.truncate(locals);
                let flags = (i64::from(f.by_pointer) * for_flags::POINTER)
                    | (i64::from(f.reverse) * for_flags::REVERSE);
                let expansion = if self.follows("Code_For", "macro_expansion_procedure_call") {
                    self.for_expansion_call(f, a, block, span)
                } else {
                    0
                };
                let mut rec = self.node(RecordTag::CodeFor, node::FOR, span);

                rec.ptr("iteration_expression", a)
                    .ptr("iteration_expression_right", b)
                    .ptr("ident_it", it)
                    .ptr("ident_it_index", index)
                    .ptr("ident_decl", it_decl)
                    .ptr("index_decl", index_decl)
                    .ptr("want_pointer_expression", pointer)
                    .ptr("want_reverse_expression", reverse)
                    .ptr("block", block)
                    .ptr("macro_expansion_procedure_call", expansion)
                    .int("for_flags", flags);

                let replacement = self.opt_expr(f.iterator.as_ref());

                rec.ptr("want_replacement_for_expansion", replacement);

                rec.str(
                    SyntaxKey::Flags,
                    f.flags
                        .iter()
                        .map(|flag| format!("#{} ", flag.name))
                        .collect::<String>()
                        .as_bytes(),
                );
                self.add(rec)
            }
            S::Break(label) | S::Continue(label) | S::Remove(label) => {
                let control = match s.kind {
                    S::Break(_) => 0,
                    S::Continue(_) => 1,
                    _ => 2,
                };
                let target = label.map_or(0, |l| self.name_ident(l.name, l.span));
                let mut rec = self.node(RecordTag::CodeLoopControl, node::LOOP_CONTROL, span);

                rec.int("control_type", control).ptr("target_ident", target);
                self.add(rec)
            }
            S::Return {
                values,
                backtick,
                macro_constant,
            } => {
                let (unsorted, written) = self.args(values);
                // The values in the order of the results, where checking found one: quoted code
                // that belongs to no procedure has none.
                let sorted = self.return_order(values, &written);
                let mut rec = self.node(RecordTag::CodeReturn, node::RETURN, span);

                rec.refs("arguments_unsorted", unsorted)
                    .refs("arguments_sorted", sorted)
                    .int(
                        "return_flags",
                        *backtick as i64 | (*macro_constant as i64) << 2,
                    );
                self.add(rec)
            }
            S::Defer {
                body,
                backtick,
                scope,
            } => {
                let block = self.stmt_block(body);
                let scope = self.opt_expr(scope.as_deref());
                let mut rec = self.node(RecordTag::CodeDefer, node::DEFER, span);

                rec.ptr("block", block)
                    .int("is_backticked", *backtick as i64)
                    .ptr(SyntaxKey::Scope, scope);
                self.add(rec)
            }
            S::Case(case) => self.case(case),
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    fn stmt_context(&mut self, s: &ast::Stmt) -> i64 {
        use ast::StmtKind as S;
        let span = s.span;

        match &s.kind {
            S::Using(boxed) => {
                let crate::ast::UsingStmt {
                    value,
                    filter,
                } = &**boxed;
                let value = self.expr(value);
                let (filter_type, filter_expression) = self.using_filter(filter);
                let mut rec = self.node(RecordTag::CodeUsing, node::USING, span);

                rec.ptr("expression", value)
                    .int("filter_type", filter_type)
                    .ptr("filter_expression", filter_expression)
                    .str(SyntaxKey::Filter, Self::filter_syntax(filter).as_bytes())
                    .int(
                        SyntaxKey::StaticFilter,
                        if filter_expression == 0 {
                            filter_type
                        } else {
                            0
                        },
                    )
                    .str(
                        SyntaxKey::FilterArguments,
                        Self::filter_arguments(filter).as_bytes(),
                    );
                self.add(rec)
            }
            S::PushContextDefer(defer) => self.push_context_defer(defer, span, &[]),
            S::PushContext(boxed) => {
                let crate::ast::PushContextStmt {
                    context,
                    body,
                    backtick,
                    bare,
                } = &**boxed;
                let context = self.expr(context);
                let block = self.stmt_block(body);
                let mut rec = self.node(RecordTag::CodePushContext, node::PUSH_CONTEXT, span);

                rec.ptr("to_push", context)
                    .ptr(SyntaxKey::OriginalContext, context)
                    .int(SyntaxKey::ContextBare, i64::from(*bare))
                    .ptr("block", block)
                    .int("push_context_flags", i64::from(*backtick));
                self.add(rec)
            }
            S::Insert(boxed) => {
                let crate::ast::InsertStmt {
                    value,
                    scope,
                    replacements,
                    flags,
                } = &**boxed;
                let rec = self.insert_syntax(value, scope.as_ref(), replacements, flags, span);

                self.add(rec)
            }
            S::Run(e) => {
                let mut rec = self.node(RecordTag::CodeDirectiveRun, node::DIRECTIVE_RUN, span);
                let e = self.expr(e);

                rec.ptr("procedure", e).ptr(SyntaxKey::RunBody, e);
                self.add(rec)
            }
            S::Assert(boxed) => {
                let crate::ast::AssertStmt {
                    cond,
                    message,
                    args,
                } = &**boxed;
                let mut rec = self.node(RecordTag::CodeDirectiveRun, node::DIRECTIVE_RUN, span);
                let text = self.c.as_deref().map_or(String::new(), |c| {
                    c.src.sources.snippet(cond.extent()).to_string()
                });
                let cond = self.expr(cond);
                let message = self.opt_expr(message.as_ref());
                let args = self.comma_values(args, span);

                rec.int("flags", run_flags::ASSERTION)
                    .str("assertion_string", text.as_bytes())
                    .ptr("message", message)
                    .ptr("procedure", cond)
                    .ptr(SyntaxKey::RunBody, cond)
                    .ptr(SyntaxKey::AssertMessage, message)
                    .ptr(SyntaxKey::AssertArgs, args);
                self.add(rec)
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    fn stmt_module(&mut self, s: &ast::Stmt) -> i64 {
        use ast::StmtKind as S;
        let span = s.span;

        match &s.kind {
            S::Import(import) => {
                let mut rec =
                    self.node(RecordTag::CodeDirectiveImport, node::DIRECTIVE_IMPORT, span);
                let (name, kind) = match &import.source {
                    ast::ImportSource::Module(name) => (name, 0),
                    ast::ImportSource::File(name) => (name, 1),
                    ast::ImportSource::Dir(name) => (name, 2),
                    ast::ImportSource::String(name) => (name, 3),
                };

                rec.str("name", name.as_bytes())
                    .int(SyntaxKey::ImportKind, kind)
                    .str(
                        SyntaxKey::Alias,
                        import
                            .name
                            .map_or(String::new(), |name| name.name.to_string())
                            .as_bytes(),
                    )
                    .int(SyntaxKey::Using, i64::from(import.using.is_some()));

                if let Some(filter) = &import.using {
                    rec.str(SyntaxKey::Filter, Self::filter_syntax(filter).as_bytes());
                    let (kind, expression) = self.using_filter(filter);

                    rec.int(SyntaxKey::FilterKind, kind)
                        .ptr(SyntaxKey::FilterExpression, expression);
                }

                let split = import.program_params_start.unwrap_or(import.params.len());

                for (field, args, present) in [
                    (
                        "module_parameters_call",
                        &import.params[..split],
                        import.module_params_present,
                    ),
                    (
                        "program_parameters_call",
                        &import.params[split..],
                        import.program_params_start.is_some(),
                    ),
                ] {
                    if present {
                        let (arguments, _) = self.args(args);
                        let mut call =
                            self.node(RecordTag::CodeProcedureCall, node::PROCEDURE_CALL, span);

                        call.refs("arguments_unsorted", arguments);
                        let call = self.add(call);

                        rec.ptr(field, call);
                    }
                }

                self.add(rec)
            }
            S::Scope(scope) => {
                let mut rec = self.node(
                    RecordTag::CodeDirectiveSetScope,
                    node::DIRECTIVE_SET_SCOPE,
                    span,
                );

                rec.int(
                    "scope_type",
                    match scope {
                        ast::ScopeKind::Export => 0,
                        ast::ScopeKind::File => 1,
                        ast::ScopeKind::Module => 2,
                    },
                );
                self.add(rec)
            }
            S::Through => {
                let rec = self.node(
                    RecordTag::CodeDirectiveThrough,
                    node::DIRECTIVE_THROUGH,
                    span,
                );
                self.add(rec)
            }
            S::Load {
                path, ..
            } => {
                let mut rec = self.node(RecordTag::CodeDirectiveLoad, node::DIRECTIVE_LOAD, span);

                rec.str("short_name", path.as_bytes());

                if let Some(c) = self.c.as_deref()
                    && (span.file.0 as usize) < c.src.sources.len()
                {
                    let from = c.src.sources.get(span.file).path.to_path();
                    let full = from.parent().unwrap_or(&from).join(&**path);

                    rec.str("fully_pathed_filename", full.to_string_lossy().as_bytes());
                }

                self.add(rec)
            }
            S::Place(e) => {
                let ident = self.expr(e);
                let mut rec = self.node(RecordTag::CodeNode, node::DIRECTIVE_PLACE, span);

                rec.ptr("ident", ident).ptr(SyntaxKey::Operand, ident);
                self.add(rec)
            }
            S::Overlay(e) => {
                let target = self.expr(e);
                let mut rec = self.node(
                    RecordTag::CodeDirectiveOverlay,
                    node::DIRECTIVE_OVERLAY,
                    span,
                );

                rec.ptr("target_expression", target);
                self.add(rec)
            }
            S::AddContext(d) => {
                let name = d.names.first().map_or(Sym::intern(""), |n| n.name);
                let decl = self.decl(d, name, None, None, true, 0);
                let mut rec = self.node(
                    RecordTag::CodeDirectiveAddContext,
                    node::DIRECTIVE_ADD_CONTEXT,
                    span,
                );

                rec.ptr("expression", decl);
                self.add(rec)
            }
            S::ModuleParameters(boxed) => {
                let crate::ast::ModuleParametersStmt {
                    params,
                    runtime_params,
                    body,
                } = &**boxed;
                let module = self.params_header(params, span);
                let program = self.params_header(runtime_params, span);
                let common = match body {
                    Some(b) => self.block(&b.stmts, 0, b.span),
                    None => 0,
                };
                let mut rec = self.node(
                    RecordTag::CodeDirectiveModuleParameters,
                    node::DIRECTIVE_MODULE_PARAMETERS,
                    span,
                );

                rec.ptr("module_parameters", module)
                    .ptr("program_parameters", program)
                    .ptr("common_code", common);
                self.add(rec)
            }
            S::Placeholder(names) => {
                let values = names
                    .iter()
                    .map(|name| self.name_ident(name.name, name.span))
                    .collect::<Vec<_>>();
                let args = self.node_list(&values, span);
                let mut rec = self.node(RecordTag::CodeNode, node::PLACEHOLDER, span);

                rec.str(SyntaxKey::DirectiveName, b"placeholder")
                    .ptr(SyntaxKey::DirectiveArgs, args);
                self.add(rec)
            }
            S::ScopeBind(bind) => {
                let scope = self.expr(&bind.scope);
                let names = bind
                    .names
                    .iter()
                    .map(|name| self.name_ident(name.name, name.span))
                    .collect::<Vec<_>>();
                let mut rec = self.node(
                    RecordTag::CodeDirectiveBindScope,
                    node::DIRECTIVE_BIND_SCOPE,
                    span,
                );

                rec.ptr("scope_argument", scope).refs("idents", names);
                self.add(rec)
            }
            S::Directive(directive) => {
                let args = self.comma_values(&directive.args, span);
                let mut rec = self.node(RecordTag::CodeNode, node::PLACEHOLDER, span);

                rec.str(
                    SyntaxKey::DirectiveName,
                    directive.name.name.as_str().as_bytes(),
                )
                .str(
                    SyntaxKey::Flags,
                    directive
                        .flags
                        .iter()
                        .map(|flag| format!(",{}", flag.name))
                        .collect::<String>()
                        .as_bytes(),
                )
                .ptr(SyntaxKey::DirectiveArgs, args);
                self.add(rec)
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    /// A parameter list as a body-less procedure header (the form `#module_parameters` takes).
    pub(super) fn params_header(&mut self, params: &[ast::Param], span: Span) -> i64 {
        let header = ast::ProcHeader {
            id: ast::AstId::fresh(),
            params: params.to_vec(),
            returns: Vec::new(),
            flags: ast::ProcFlags::default(),
            foreign: None,
            modify: Vec::new(),
            notes: Vec::new(),
            span,
            operator: None,
            baked: false,
        };
        let lit = ast::ProcLit::new(Arc::new(header), None);

        self.proc(&lit, &[], None, span)
    }

    fn case(&mut self, case: &ast::Case) -> i64 {
        let cond = self.comma_values(&case.values, case.span);
        let then_block = self.block(&case.body, 1, case.span);
        let mut rec = self.node(RecordTag::CodeCase, node::CASE, case.span);

        rec.ptr("condition", cond)
            .ptr("then_block", then_block)
            .int("marked_as_fallthrough", case.through as i64);
        self.add(rec)
    }

    fn switch(&mut self, value: &ast::Expr, cases: &[ast::Case], flags: i64, span: Span) -> i64 {
        self.switch_accepting(value, cases, flags, None, span)
    }

    /// A switch; `accepted` is the index of the case a static switch (`#if x == {`) took.
    fn switch_accepting(
        &mut self,
        value: &ast::Expr,
        cases: &[ast::Case],
        flags: i64,
        accepted: Option<usize>,
        span: Span,
    ) -> i64 {
        let value = self.expr(value);
        let mark = self.open_blocks.len();
        let case_ids = cases.iter().map(|case| self.case(case)).collect::<Vec<_>>();
        let accepted_case = accepted.and_then(|i| case_ids.get(i).copied());
        let mut block = self.node(RecordTag::CodeBlock, node::BLOCK, span);

        block.int("block_type", 1).refs("statements", case_ids);
        let block = self.add(block);

        self.adopt_blocks(mark, block);

        let mut rec = self.node(RecordTag::CodeIf, node::IF, span);

        rec.ptr("condition", value)
            .ptr("then_block", block)
            .int("if_flags", flags);

        if let Some(case) = accepted_case {
            rec.ptr("static_if_accepted_case", case);
        }

        self.add(rec)
    }
}
