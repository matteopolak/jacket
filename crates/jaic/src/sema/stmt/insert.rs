//! `#insert` statements and the scopes they publish into.
use crate::ast::StmtKind as S;
use crate::diagnostics::Code;
use crate::sema::block_names::DeclaredBy;
use crate::sema::lower::{
    FnCtx, InsertReplacements, LoopFrame, LoopRemove, MacroFrame, Operand, Origin,
};
use crate::sema::opened_enums::body_constants;
use crate::sema::scope::{EntityId, EntityKind, ScopeKind};
use crate::sema::{
    Arc, Compiler, Diagnostic, HashMap, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, scope,
};

impl Compiler {
    pub(super) fn check_insert(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::InsertStmt,
        span: Span,
    ) -> Result<()> {
        let depth = self.code_insert_depth;
        let result = self.check_insert_nested(f, scope, stmt, span);

        self.code_insert_depth = depth;
        result
    }

    fn check_insert_nested(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::InsertStmt,
        span: Span,
    ) -> Result<()> {
        let ast::InsertStmt {
            value,
            flags,
            scope: target,
            replacements,
        } = stmt;
        let target = target.as_ref();
        // `#insert `Name`: the name is the macro caller's.
        let (operand_scope, operand) = match (&value.kind, f.backtick_scope, f.macros.last()) {
            (ast::ExprKind::Backtick(inner), Some(caller), _) => (caller, &**inner),
            (ast::ExprKind::Backtick(inner), None, Some(frame)) => (frame.caller_scope, &**inner),
            _ => (scope, value),
        };
        let mut op = self.eval_insert_operand(operand_scope, operand)?;
        // `#insert,scope(code) "text"`: the text becomes Code inserted there.
        let string_payload = target.is_some()
            && matches!(
                &op,
                Operand::Const {
                    value: Value::String(_),
                    ..
                }
            );

        if string_payload {
            let stmts = self.insert_stmts_from(op, value.span)?;
            let block = ast::Block {
                stmts,
                span: value.span,
                checks_off: crate::ast::CheckBits::NONE,
            };
            let code = self.add_code(Arc::new(ast::CodeBody::Block(block)), scope);

            op = Operand::Const {
                ty: TypeId::CODE,
                value: Value::Code(code),
                untyped: false,
                origin: Origin::Computed,
            };
        }

        if let Operand::Const {
            value: Value::Code(code),
            ..
        } = op
        {
            self.enter_code_insert(span)?;

            // The body of a for_expansion loop.
            if let Some(frame_index) = f
                .macros
                .iter()
                .rposition(|m| m.for_body.as_ref().is_some_and(|b| b.code == code))
            {
                let replacement = |name: &str| {
                    replacements
                        .iter()
                        .find(|r| r.name.is_some_and(|n| n.name.as_str() == name))
                        .map(|r| r.value.clone())
                };
                let replacements = InsertReplacements {
                    loop_index: f.loops.len(),
                    scope,
                    macros: f.macros.clone(),
                    caller_code_macros: f.caller_code_macros,
                    break_: replacement("break"),
                    continue_: replacement("continue"),
                    remove: replacement("remove"),
                };

                return self.insert_for_body(f, frame_index, replacements, span);
            }

            let body = self.pr.codes[code.0 as usize].clone();

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                let output = match &*body {
                    ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => vec![e.span],
                    ast::CodeBody::Stmt(s) => vec![s.span],
                    ast::CodeBody::Block(b) => b.stmts.iter().map(|s| s.span).collect(),
                };

                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::Expansion {
                        site: span,
                        output,
                    },
                );
            }

            // Inserted code resolves names where it was written, unless `,scope()` names
            // the insertion site, `,scope(other_code)` another code's scope or
            // `,scope(s)` a `Scope`, whose end is then the end of the insertion.
            let mut scope_target = None;
            let code_scope = match target {
                Some(t) => match self.eval_const(scope, t, None).map_err(|error| {
                    if error.code == Code::LocalNotAccessible {
                        Box::new(Diagnostic::new(
                            Code::InsertScope,
                            t.span,
                            "#insert,scope(...) needs a Code or a Scope value",
                        ))
                    } else {
                        error
                    }
                })? {
                    Operand::Const {
                        value: Value::Code(other),
                        ..
                    } => {
                        let target = self.pr.code_scopes[other.0 as usize];

                        if self.pr.unscoped_codes.contains_key(&(code.0 as usize)) {
                            self.code_scope_at(code, target)
                        } else {
                            target
                        }
                    }
                    Operand::Const {
                        value: Value::Scope(named),
                        ..
                    } => {
                        scope_target = Some(named);
                        named
                    }
                    _ => {
                        return err(
                            Code::InsertScope,
                            t.span,
                            "#insert,scope(...) needs a Code or a Scope value",
                        );
                    }
                },
                None if flags.iter().any(|fl| fl.name.as_str() == "scope") => scope,
                None => self.code_scope_at(code, scope),
            };
            // `Top :: #code()` is evaluated in its file's constant-thunk scope: that file.
            let code_scope = self.written_scope(code_scope);
            let inner = self.new_hidden_scope(code_scope);
            let unbraced = string_payload || !matches!(&*body, ast::CodeBody::Block(_));

            if unbraced {
                self.ns.scopes[inner.0 as usize].inserted_into = Some(scope);
            }

            self.ns.scopes[inner.0 as usize].proc_depth = self.scope(scope).proc_depth;

            // Constants inserted into a file or module scope are declared there (and
            // reported to the metaprogram like any top-level declaration).
            if target.is_some()
                && matches!(
                    self.scope(code_scope).kind,
                    ScopeKind::File | ScopeKind::Module
                )
            {
                let statements = match &*body {
                    ast::CodeBody::Block(b) => b.stmts.as_slice(),
                    ast::CodeBody::Stmt(stmt) => std::slice::from_ref(stmt),
                    ast::CodeBody::Expr(_) | ast::CodeBody::Null(_) => &[],
                };

                let home = self.insert_home(scope, target, code_scope);

                for stmt in statements {
                    if let S::Decl(decl) = &stmt.kind
                        && !decl.backtick
                        && f.hoisted_consts.insert((inner, decl.id))
                    {
                        for constant in body_constants(stmt)? {
                            let _ = self.declare_local_consts(home, home, &constant);
                        }
                    }
                }
            }

            // Code written in a macro's caller returns from the caller, not from the macro.
            let saved_caller_code = f.caller_code_macros;

            if let Some(frame) = f.macros.last()
                && self.scope_within(self.pr.code_scopes[code.0 as usize], frame.caller_scope)
            {
                f.caller_code_macros = Some(f.macros.len());
            }

            let previous_lifetime_site = f.lifetime_enter_site(Some(span));
            let region = scope_target.map(|named| f.mark_defers(Some(named)));
            let outer_place = f.typed;

            f.typed = self.expansion_place(f, scope);
            let result = match &*body {
                ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => {
                    self.check_expr(f, inner, e, None).map(|_| ())
                }
                ast::CodeBody::Stmt(stmt) => self
                    .check_block_stmts(f, inner, std::slice::from_ref(stmt))
                    .and_then(|()| self.ide_require_parsed_body(stmt.span)),
                ast::CodeBody::Block(b) if string_payload => {
                    self.check_block_stmts(f, inner, &b.stmts)
                }
                ast::CodeBody::Block(b) => self
                    .check_scoped(
                        f,
                        inner,
                        &ast::Stmt {
                            kind: S::Block(b.clone()),
                            span: b.span,
                            notes: ast::Notes::default(),
                        },
                    )
                    .and_then(|()| self.ide_require_parsed_body(b.span)),
            };

            let result = match region {
                Some(region) => result.and_then(|()| {
                    if !f.b.is_terminated() {
                        self.emit_defers(f, region.position(), span)?;
                    }

                    f.truncate_defers(region.position());
                    Ok(())
                }),
                None => result,
            };

            f.typed = outer_place;
            f.lifetime_restore_site(previous_lifetime_site);
            f.caller_code_macros = saved_caller_code;
            // Only a brace-less payload declares in the receiving lexical block.
            // Its wrapper supplies captured lookup without adding a lexical boundary.
            result?;

            if unbraced {
                self.publish_insert_scope(inner, scope, span)?;
            }

            return Ok(());
        }

        let stmts = self.insert_stmts_from(op, value.span)?;

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Expansion {
                    site: span,
                    output: stmts.iter().map(|s| s.span).collect(),
                },
            );
        }

        self.check_constants_added(scope, &stmts, (span, DeclaredBy::Insert))?;

        let previous_lifetime_site = f.lifetime_enter_site(Some(span));
        let result = self.check_block_stmts(f, scope, &stmts);

        f.lifetime_restore_site(previous_lifetime_site);
        result
    }

    /// Whether `scope` is `outer` or lexically inside it.
    pub(in crate::sema) fn scope_within(&self, mut scope: ScopeId, outer: ScopeId) -> bool {
        loop {
            if scope == outer {
                return true;
            }

            match self.scope(scope).parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// Keep inserted declarations' canonical entities and captured lookup scope,
    /// while making their bindings visible in the receiving lexical scope.
    /// Where constants inserted at `code_scope` are declared. A file's scope holds what is private
    /// to it (`#scope_file`); the rest of what a file declares is the module's, and so is what is
    /// inserted into the scope of a `Code` named `target` that the module's own scope declares.
    fn insert_home(
        &mut self,
        scope: ScopeId,
        target: Option<&ast::Expr>,
        code_scope: ScopeId,
    ) -> ScopeId {
        let Some(ast::Expr {
            kind: ast::ExprKind::Ident(name, _),
            ..
        }) = target
        else {
            return code_scope;
        };

        if self.scope(code_scope).kind != ScopeKind::File {
            return code_scope;
        }

        let named = self.lookup(scope, *name).unwrap_or_default();
        let module = self.scope(code_scope).module;
        let module_scope = self.ns.modules[module.0 as usize].scope;

        if named.iter().any(|&id| {
            let entity = self.entity(id);

            entity.scope == module_scope && !entity.file_private
        }) {
            module_scope
        } else {
            code_scope
        }
    }

    fn publish_insert_scope(&mut self, source: ScopeId, target: ScopeId, at: Span) -> Result<()> {
        // Declaration/hoisting order determines which collision is diagnosed first.
        let mut publish = Vec::new();

        for (id, name) in self.declared(source) {
            let existing = self
                .scope_names(target, name)
                .map_or(&[][..], |ids| ids.as_slice());
            let mut already_bound = false;

            for old in self.diag.bound_entities(existing) {
                let new = self.entity(id);
                let previous = self.entity(old);
                let same_binding = id == old
                    || match (&new.kind, &previous.kind) {
                        // A macro backtick declaration may already have put
                        // the same local in its caller's scope.
                        (
                            EntityKind::Local {
                                ty,
                                addr,
                                depth,
                            },
                            EntityKind::Local {
                                ty: old_ty,
                                addr: old_addr,
                                depth: old_depth,
                            },
                        ) => ty == old_ty && addr == old_addr && depth == old_depth,
                        (
                            EntityKind::Decl {
                                decl, ..
                            },
                            EntityKind::Decl {
                                decl: old_decl, ..
                            },
                        ) => decl.backtick && Arc::ptr_eq(decl, old_decl),
                        _ => false,
                    };

                if same_binding {
                    already_bound = true;
                    continue;
                }

                if let (
                    EntityKind::Decl {
                        decl, ..
                    },
                    EntityKind::Decl {
                        decl: old_decl, ..
                    },
                ) = (&new.kind, &previous.kind)
                    && scope::may_overload(decl)
                    && scope::may_overload(old_decl)
                {
                    continue;
                }

                return Err(Box::new(
                    Diagnostic::new(
                        Code::AlreadyDeclaredScope,
                        new.span,
                        format!("`{name}` is already declared in this scope"),
                    )
                    .with_label("declared again here")
                    .with_note(
                        previous.span,
                        if previous.span == new.span {
                            format!(
                                "`{name}` was declared by an earlier insertion of the same Code"
                            )
                        } else {
                            format!("`{name}` is first declared here")
                        },
                    )
                    .with_note(at, "this Code is inserted here"),
                ));
            }

            if !already_bound {
                if let EntityKind::Decl {
                    decl,
                    index,
                } = &self.entity(id).kind
                    && decl.kind == ast::DeclKind::Const
                {
                    let (decl, index) = (decl.clone(), *index);
                    let by = (at, DeclaredBy::Insert);

                    self.check_unused_outside(target, &decl.names[index], &decl, by)?;
                }

                publish.push((name, id));
            }
        }

        // Check newly formed overload sets now: an unreferenced enclosing body
        // may be checked after the driver's earlier declared-overload check.
        // The regular checker uses the logical receiving namespace while the
        // entities keep their captured lookup scopes.
        let mut sets = Vec::<Vec<EntityId>>::new();
        let mut set_indices = HashMap::<Sym, usize>::default();

        for &(name, id) in &publish {
            let index = *set_indices.entry(name).or_insert_with(|| {
                let index = sets.len();

                sets.push(
                    self.scope_names(target, name)
                        .map_or_default(|ids| ids.to_vec()),
                );
                index
            });

            sets[index].push(id);
        }

        for ids in sets {
            if ids.len() > 1 {
                self.check_identical_overloads(&ids)?;
            }
        }

        // Validate the complete namespace before publishing any of it. A bad
        // insertion must not leave a partially published set of declarations.
        for (name, id) in publish {
            self.bind_name(target, name, id);
        }

        let usings = self.scope(source).usings.clone();

        if !usings.is_empty() {
            self.scope_mut(target).usings.extend(usings);
            self.namespace_changed(target);
        }

        Ok(())
    }

    fn insert_for_body(
        &mut self,
        f: &mut FnCtx,
        frame_index: usize,
        replacements: InsertReplacements,
        span: Span,
    ) -> Result<()> {
        let frame: MacroFrame = f.macros[frame_index].clone();
        let body = frame.for_body.clone().unwrap();
        // The names this insertion adds for the body live in a scope of its own: a macro may
        // insert the body more than once, and the editor reads them after the check.
        let names = self.new_hidden_scope(body.scope);

        // A for_expansion that forwards its body (`for_expansion(*inner, body, flags)`):
        // the macro inserting it declared `it` / `it_index` in its own caller's scope.
        if frame_index + 1 < f.macros.len() {
            let inserter = f.macros.last().unwrap().caller_scope;

            for name in ["it", "it_index"] {
                let name = Sym::intern(name);
                let missing = self
                    .scope_names(body.scope, name)
                    .is_none_or(|ids| ids.is_empty());
                let found = self
                    .scope_names(inserter, name)
                    .and_then(|ids| ids.last().copied());

                if missing && let Some(id) = found {
                    let kind = self.entity(id).kind.clone();

                    self.add_entity(names, name, span, kind, false);
                }
            }
        }

        // The types of the `it` / `it_index` the macro declares, for the loop's name hints.
        let declared = ["it", "it_index"].map(|name| {
            let id = [names, body.scope].into_iter().find_map(|holder| {
                self.scope_all_names(holder)
                    .get(&Sym::intern(name))?
                    .last()
                    .copied()
            })?;

            match self.entity(id).kind {
                EntityKind::Local {
                    ty, ..
                } => Some(ty),
                _ => None,
            }
        });

        self.ide_note_loop_hints(body.name_spans, body.iterated, declared);

        // Alias custom iterator names to the macro's `it` / `it_index`. The renamed
        // originals are hidden from the body, so an enclosing `it_index` stays visible.
        let mut hidden = Vec::new();
        let aliases = [(body.it_name, "it"), (body.index_name, "it_index")];

        for ((alias, original), at) in aliases.into_iter().zip(body.name_spans) {
            if alias.as_str() == original {
                continue;
            }

            let original = Sym::intern(original);
            let Some((holder, id)) = [names, body.scope].into_iter().find_map(|holder| {
                let id = *self.scope_names(holder, original)?.last()?;
                Some((holder, id))
            }) else {
                if let Some(at) = at {
                    let iterator = self.proc(frame.proc);
                    let (name, header) = (iterator.name, iterator.lit.header.span);

                    return Err(Box::new(
                        Diagnostic::new(
                            Code::UnknownIdentifier,
                            at,
                            format!("the iterator declares no `{original}` for `{alias}` to name"),
                        )
                        .with_note(
                            self.declared_name_span(header),
                            format!("`{name}` is declared here"),
                        ),
                    ));
                }

                continue;
            };
            let kind = self.entity(id).kind.clone();
            let alias_id = self.add_entity(names, alias, at.unwrap_or(span), kind, false);

            if at.is_some() && self.ed.is_live() {
                self.ide_note_entity(alias_id);
            }

            if let Some(ids) = self.scope_names_mut(holder, original) {
                ids.retain(|&e| e != id);
            }

            self.namespace_changed(holder);

            if holder == body.scope {
                hidden.push((original, id));
            }
        }

        // ``for c, `it_index: text`` in a macro: the backticked names are also the macro
        // caller's, sharing the loop's storage, as for a loop over an array.
        if let Some((caller, backticks)) = body.caller_names {
            for (name, _) in [body.it_name, body.index_name]
                .into_iter()
                .zip(backticks)
                .filter(|&(_, backtick)| backtick)
            {
                let Some(id) = [names, body.scope]
                    .into_iter()
                    .find_map(|holder| self.scope_names(holder, name)?.last().copied())
                else {
                    continue;
                };
                let kind = self.entity(id).kind.clone();

                self.add_entity(caller, name, span, kind, false);
            }
        }

        // Inserted loop controls target the macro's innermost loop. Forward its array
        // removal state as well as jump/defer state; a numeric loop still has no remove.
        let (brk, cont, defer_depth, remove) = match f.loops.last() {
            Some(l) if f.loops.len() > frame.loop_depth => (
                l.break_block,
                l.continue_block,
                l.defer_depth.clone(),
                l.remove.clone(),
            ),
            _ => (
                frame.exit_block,
                frame.exit_block,
                frame.defer_depth.clone(),
                LoopRemove::Unsupported(
                    "remove needs a for loop over an array around the inserted code".into(),
                ),
            ),
        };

        f.loops.push(LoopFrame {
            label: body.label,
            break_block: brk,
            continue_block: cont,
            defer_depth,
            remove,
        });
        let saved = f.macros.split_off(frame_index);

        f.insert_replacements.push(replacements);
        let place = self.expansion_place(f, names);
        let result = self.checking_at(f, place, |compiler, f| {
            compiler.check_scoped(f, names, &body.body)
        });

        for (original, id) in hidden {
            self.bind_name(body.scope, original, id);
        }

        f.insert_replacements.pop();
        f.macros.extend(saved);
        f.loops.pop();
        result
    }

    /// A `break` / `continue` / `remove` aimed at an inserted for-loop body whose
    /// `#insert` replaced it: check the replacement at the insertion site instead.
    /// `which` picks the replacement; returns false when there is none.
    pub(super) fn try_insert_replacement(
        &mut self,
        f: &mut FnCtx,
        label: Option<Sym>,
        which: fn(&InsertReplacements) -> &Option<ast::Expr>,
    ) -> Result<bool> {
        let target = match label {
            Some(l) => f.loops.iter().rposition(|lp| lp.label == Some(l)),
            None => f.loops.len().checked_sub(1),
        };
        let Some(target) = target else {
            return Ok(false);
        };
        let Some(pos) = f
            .insert_replacements
            .iter()
            .rposition(|r| r.loop_index == target)
        else {
            return Ok(false);
        };
        let Some(code) = which(&f.insert_replacements[pos]).clone() else {
            return Ok(false);
        };
        let InsertReplacements {
            scope,
            ref macros,
            caller_code_macros,
            ..
        } = f.insert_replacements[pos];
        let macros = macros.clone();
        // The replacement runs as written in the macro: inside its expansion, without the
        // body's loop and the replacements of this and inner inserts.
        let saved_loops = f.loops.split_off(target);
        let saved_reps = f.insert_replacements.split_off(pos);
        let saved_macros = std::mem::replace(&mut f.macros, macros);
        let saved_caller_code = std::mem::replace(&mut f.caller_code_macros, caller_code_macros);
        let saved_backtick = f.backtick_scope.take();
        let inner = self.new_hidden_scope(scope);
        let result = match &code.kind {
            ast::ExprKind::Block(block) => self.check_block_stmts(f, inner, &block.stmts),
            _ => self.check_expr(f, inner, &code, None).map(|_| ()),
        };

        f.loops.extend(saved_loops);
        f.insert_replacements.extend(saved_reps);
        f.macros = saved_macros;
        f.caller_code_macros = saved_caller_code;
        f.backtick_scope = saved_backtick;
        result.map(|()| true)
    }
}
