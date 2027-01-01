//! Collecting a struct's fields and the implicit context type.
use super::model::{FieldDecl, FieldItem, MemberAlias, member_path, member_path_spans};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::sema::TypeState;
use crate::sema::err_help;
use crate::sema::exported_variables::reject_export;
use crate::sema::lower::Operand;
use crate::sema::opened_enums::body_constants;
use crate::sema::scope::{EntityKind, Resolved, ScopeKind, UsingEntry};
use crate::sema::{Arc, Compiler, Result, ScopeId, Span, Sym, TypeId, Value, ast, err};
use crate::types::TypeKind;

impl Compiler {
    pub(super) fn collect_fields(
        &mut self,
        scope: ScopeId,
        stmts: &[ast::Stmt],
        out: &mut Vec<FieldItem>,
    ) -> Result<()> {
        for stmt in stmts {
            match &stmt.kind {
                ast::StmtKind::Assign {
                    ..
                } => {
                    out.push(FieldItem::Default(stmt.clone(), scope));
                }
                ast::StmtKind::Decl(decl) if decl.kind == ast::DeclKind::Var => {
                    self.ty.collect_decl_fields(scope, decl, out)?;
                }
                ast::StmtKind::Decl(decl)
                    if decl.value.get().is_some_and(
                        |v| matches!(&v.kind, E::UnknownDirective(d) if d.kind.is_library()),
                    ) =>
                {
                    return err(
                        Code::LibraryNotAtTopLevel,
                        decl.span,
                        "a library is declared at the top level of a file, not inside a struct",
                    );
                }
                ast::StmtKind::StaticIf(boxed) => {
                    let crate::ast::StaticIfStmt {
                        cond,
                        then_branch,
                        else_branch,
                        ..
                    } = &**boxed;
                    let taken = self.eval_static_condition(scope, cond)?;

                    self.ide_note_branches(boxed, taken);
                    self.collect_fields(
                        scope,
                        if taken {
                            then_branch
                        } else {
                            else_branch
                        },
                        out,
                    )?;
                }
                ast::StmtKind::Insert(boxed) => {
                    let crate::ast::InsertStmt {
                        value, ..
                    } = &**boxed;

                    // The descriptors of this struct's variadic arguments must exist before the
                    // inserted code reads them.
                    if let ScopeKind::Struct(owner) = self.scope(scope).kind {
                        self.build_variadic_cases(owner, value.span)?;
                    }

                    let inserted = self.eval_insert_stmts(scope, value)?;

                    // Constants the inserted text declares are members like any written in the
                    // body, visible to the fields that follow and to the struct's users.
                    for stmt in &inserted {
                        for decl in body_constants(stmt)? {
                            self.add_struct_constant(scope, &decl);
                        }
                    }

                    self.within_code_insert(value.span, |c| {
                        c.collect_fields(scope, &inserted, out)
                    })?;
                }
                ast::StmtKind::Place(e) => {
                    let Some(path) = member_path(e) else {
                        return err_help(
                            Code::StructOverlayNeedsField,
                            e.span,
                            "`#place` needs the name of a member",
                            "write `#overlay(member)` before the member that shares its storage",
                        );
                    };

                    out.push(FieldItem::Place(path, member_path_spans(e), e.span));
                }
                ast::StmtKind::Overlay(e) => {
                    let Some(path) = member_path(e) else {
                        return err_help(
                            Code::StructOverlayNeedsField,
                            e.span,
                            "`#overlay` needs the name of a member",
                            "write `#overlay(member)`, or `#overlay(member.inner)` for a member of a member",
                        );
                    };

                    out.push(FieldItem::Overlay(path, member_path_spans(e), e.span));
                }
                ast::StmtKind::Expr(e) => match &e.kind {
                    E::Struct(lit) => {
                        // Anonymous nested struct/union: its members are reachable directly.
                        self.check_struct_modify(Sym::intern("anonymous"), lit)?;
                        let t = self.new_struct_type(
                            Sym::intern("anonymous"),
                            lit.clone(),
                            scope,
                            Vec::new(),
                            None,
                        );

                        out.push(FieldItem::Field(FieldDecl {
                            name: None,
                            ty: t,
                            using: true,
                            as_: false,
                            notes: Vec::new(),
                            span: e.span,
                            init: None,
                            scope,
                            align: None,
                            filter: None,
                        }));
                    }
                    E::Call {
                        ..
                    } => self.collect_macro_fields(scope, stmt, e.span, out)?,
                    // Its members are constants of the struct already.
                    E::Enum(_) => {
                        body_constants(stmt)?;
                    }
                    _ => {
                        return err_help(
                            Code::StructUnexpectedExpressionBody,
                            e.span,
                            "an expression cannot stand alone in a struct body",
                            "declare a member as `name: Type;`, or write `using` before a member to bring in its fields",
                        );
                    }
                },
                ast::StmtKind::Assert(boxed) => {
                    self.check_static_assert_stmt(scope, boxed, stmt.span)?;
                }
                ast::StmtKind::Using(boxed) => {
                    let crate::ast::UsingStmt {
                        value,
                        filter,
                    } = &**boxed;

                    // `using inner.member;` naming fields of this struct: an alias.
                    if let Some(path) = member_path(value)
                        && out.iter().any(|item| match item {
                            FieldItem::Field(d) => d.name == Some(path[0]),
                            FieldItem::Declaration(_, d) => {
                                d.names.iter().any(|n| n.name == path[0])
                            }
                            _ => false,
                        })
                    {
                        out.push(FieldItem::Alias(MemberAlias {
                            path,
                            filter: filter.clone(),
                        }));
                        continue;
                    }

                    // `using Some_Module;` makes the module's names visible inside the struct.
                    if let Operand::Module(m) = self.eval_const(scope, value, None)? {
                        let entry = self.filter_using_entry(
                            scope,
                            UsingEntry::Module(m, None),
                            filter,
                            stmt.span,
                        )?;

                        self.push_using(scope, entry);

                        continue;
                    }

                    // `using Other_Struct;` imports another struct's fields.
                    let t = self.eval_type(scope, value)?;

                    self.ty.check_using_target(t, value.span)?;

                    // `using Some_Enum;` makes its members visible inside the struct.
                    if matches!(self.ty.types.kind(t), TypeKind::Enum(_)) {
                        let entry =
                            self.filter_using_entry(scope, UsingEntry::Type(t), filter, stmt.span)?;

                        self.push_using(scope, entry);

                        continue;
                    }

                    out.push(FieldItem::Field(FieldDecl {
                        name: None,
                        ty: t,
                        using: true,
                        as_: false,
                        notes: Vec::new(),
                        span: stmt.span,
                        init: None,
                        scope,
                        align: None,
                        filter: Some(filter.clone()),
                    }));
                }
                ast::StmtKind::StaticSwitch(boxed) => {
                    let crate::ast::SwitchStmt {
                        value,
                        cases,
                        ..
                    } = &**boxed;
                    let taken: Vec<ast::Stmt> = self
                        .static_switch_cases(scope, value, cases)?
                        .iter()
                        .flat_map(|case| case.body.iter().cloned())
                        .collect();

                    self.collect_fields(scope, &taken, out)?;
                }
                ast::StmtKind::Block(_)
                | ast::StmtKind::If {
                    ..
                }
                | ast::StmtKind::Switch(_)
                | ast::StmtKind::While(_)
                | ast::StmtKind::For(_)
                | ast::StmtKind::Break(_)
                | ast::StmtKind::Continue(_)
                | ast::StmtKind::Remove(_)
                | ast::StmtKind::Return {
                    ..
                }
                | ast::StmtKind::Defer {
                    ..
                }
                | ast::StmtKind::PushContext(_) => {
                    return err_help(
                        Code::StructUnexpectedStatementBody,
                        stmt.span,
                        "a statement cannot stand in a struct body",
                        "move it into a procedure; `#if` chooses members at compile time",
                    );
                }
                _ => {}
            }
        }

        Ok(())
    }

    pub(in crate::sema) fn resolve_field_decl_type(
        &mut self,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
    ) -> Result<TypeId> {
        if let Some(ty) = decl
            .names
            .first()
            .and_then(|n| self.ty.field_types.get(&scope)?.get(&n.name))
        {
            return Ok(*ty);
        }

        let key = (scope, decl.id);

        if !self.ty.field_type_pending.insert(key) {
            return err_help(
                Code::StructCycleFieldTypes,
                decl.span,
                "the type of this field depends on itself",
                "write the type directly, or move the constant or field it depends on out of the cycle",
            );
        }

        let result = self.field_decl_type_inner(scope, decl);

        self.ty.field_type_pending.remove(&key);

        if let Ok(ty) = result {
            for name in &decl.names {
                self.ty
                    .field_types
                    .entry(scope)
                    .or_default()
                    .insert(name.name, ty);
            }
        }

        result
    }

    fn field_decl_type_inner(&mut self, scope: ScopeId, decl: &Arc<ast::Decl>) -> Result<TypeId> {
        let ty = match (&decl.ty, decl.value.get()) {
            (Some(t), _) => {
                let ty = self.eval_type(scope, t)?;

                self.require_value_type(ty, t.span)?;
                ty
            }
            (None, Some(v)) => {
                let op = self.eval_const(scope, v, None)?;

                match op {
                    Operand::Const {
                        ty,
                        value,
                        untyped: true,
                        ..
                    } => self.ty.declared_untyped(ty, &value),
                    Operand::Type(_) => TypeId::TYPE,
                    Operand::Procs(p) if p.len() == 1 => self.proc_type(p[0], v.span)?,
                    other => other.ty(),
                }
            }
            (None, None) => {
                return err(Code::InternalError, decl.span, "field needs a type");
            }
        };
        Ok(ty)
    }

    pub(super) fn resolve_decl_fields(
        &mut self,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
        out: &mut Vec<FieldItem>,
    ) -> Result<()> {
        if let Some(flag) = decl.flags().iter().find(|f| f.name.as_str() == "no_reset") {
            return err(
                Code::NoResetMember,
                flag.span,
                "`#no_reset` marks a global variable, not a struct member",
            );
        }

        reject_export(decl, "a struct member")?;

        let ty = self.resolve_field_decl_type(scope, decl)?;
        let filter = self.field_using_filter(scope, decl, ty)?;
        let align = match &decl.align() {
            Some(a) => Some(self.eval_align(scope, a)?),
            None => None,
        };
        let notes: Vec<ast::Note> = decl.notes.iter().cloned().collect();

        for (index, name) in decl.names.iter().enumerate() {
            self.note_declaration_type(scope, (decl.id, index), ty);
            out.push(FieldItem::Field(FieldDecl {
                name: Some(name.name),
                ty,
                using: decl.using,
                as_: decl.as_,
                notes: notes.clone(),
                span: name.span,
                init: decl.value.get().cloned(),
                scope,
                align,
                filter: filter.clone(),
            }));
        }

        Ok(())
    }

    /// The synthesized `#Context` type: Preload's `FIRST_ADD_CONTEXT` followed by every
    /// `#add_context`, ordered by member name, so the layout depends on which members exist and
    /// not on the order modules load in, or on where they are found.
    pub fn context_type(&mut self, span: Span) -> Result<TypeId> {
        if let Some(t) = self.ty.context_type {
            return Ok(t);
        }

        self.expand_all()?;
        let mut extra = self.base_context_members()?;

        // Code run by either may have asked for the type and made it.
        if let Some(t) = self.ty.context_type {
            return Ok(t);
        }

        let mut added = self.ns.add_contexts.clone();

        added.sort_by_cached_key(|(decl, home)| self.context_member_key(decl, *home));
        extra.extend(added);
        let lit = Arc::new(ast::StructLit {
            id: ast::AstId::fresh(),
            kind: ast::StructKind::Struct,
            params: Vec::new(),
            body: Vec::new(),
            flags: ast::StructFlags::default(),
            tag: None,
            modify: Vec::new(),
            notes: Vec::new(),
            // Declared nowhere: whichever use asked first must not be what the type is keyed by.
            span: Span::NONE,
        });
        let root = self.ns.root_scope;
        let ty = self.new_struct_type(Sym::intern("Context"), lit, root, Vec::new(), None);
        let s = self.ty.types.as_struct(ty).unwrap();
        // `#add_context name :: value;` adds a constant member (`#Context._Iprof.Zone()`), not a
        // field. It is resolved where it was declared.
        let (consts, extra): (Vec<_>, Vec<_>) = extra
            .into_iter()
            .partition(|(decl, _)| decl.kind == ast::DeclKind::Const);
        let struct_scope = self.ty.struct_asts[&s].scope;

        for (decl, home) in consts {
            self.add_context_constant(struct_scope, &decl, home);
        }

        self.ty.struct_asts.get_mut(&s).unwrap().extra = extra;
        self.ty.context_type = Some(ty);
        self.layout_struct(s, span)?;
        Ok(ty)
    }

    /// The members of Preload's `FIRST_ADD_CONTEXT`, each with the scope it is resolved in.
    fn base_context_members(&mut self) -> Result<Vec<(Arc<ast::Decl>, ScopeId)>> {
        let mut members = Vec::new();
        let Some(preload) = self.ns.preload else {
            return Ok(members);
        };
        let ids = self.module_declarations(preload, Sym::intern("FIRST_ADD_CONTEXT"))?;

        if let Some(&id) = ids.first()
            && let Resolved::Const {
                value: Value::Code(code),
                ..
            } = self.resolve_entity(id)?
        {
            let body = self.pr.codes[code.0 as usize].clone();
            // The base context struct lives in Runtime_Support.
            let scope = match self.ns.runtime_support {
                Some(m) => self.ns.modules[m.0 as usize].scope,
                None => self.pr.code_scopes[code.0 as usize],
            };
            let statements = match &*body {
                ast::CodeBody::Block(block) => block.stmts.as_slice(),
                ast::CodeBody::Stmt(stmt) => std::slice::from_ref(stmt),
                ast::CodeBody::Expr(_) | ast::CodeBody::Null(_) => &[],
            };

            for stmt in statements {
                if let ast::StmtKind::AddContext(decl) = &stmt.kind {
                    members.push((decl.clone(), scope));
                }
            }
        }

        Ok(members)
    }

    /// The type of `expr` when it is `context.name` for a member of the base context. No
    /// `#add_context` changes that type, so it is known before the Context is laid out, which
    /// needs every pending `#insert` run: a default like `allocator := context.allocator` must
    /// not make a procedure's signature wait on compile-time code that calls the procedure.
    pub(in crate::sema) fn base_context_member_type(
        &mut self,
        expr: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        let E::Member(base, name, _) = &expr.kind else {
            return Ok(None);
        };

        if !matches!(base.kind, E::Context) || self.ty.context_type.is_some() {
            return Ok(None);
        }

        for (decl, scope) in self.base_context_members()? {
            if decl.kind == ast::DeclKind::Const {
                continue;
            }

            let ty = self.resolve_field_decl_type(scope, &decl)?;

            if decl.names.iter().any(|n| n.name == name.name) {
                return Ok(Some(ty));
            }

            // `using base: Context_Base` brings in the members a context starts with.
            if decl.using
                && let Some((_, member)) = self.find_member(ty, name.name, expr.span)?
            {
                return Ok(Some(member));
            }
        }

        Ok(None)
    }
}

impl Compiler {
    /// Where an `#add_context` goes among the others: the name it declares, which is unique,
    /// compared by spelling and not by symbol number (that follows the order names were first
    /// seen). Members named `_` share a name, so they go by their module's name, the path of
    /// their file below the module's folder, and their place in that file.
    pub(in crate::sema) fn context_member_key(
        &self,
        decl: &ast::Decl,
        home: ScopeId,
    ) -> (String, String, String, u32) {
        let name = decl.names.first().map_or("", |n| n.name.as_str());

        if name != "_" {
            return (name.to_string(), String::new(), String::new(), 0);
        }

        let module = &self.ns.modules[self.scope(home).module.0 as usize];
        let dir = module
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map_or_default(|d| self.src.canon(d));
        let file = self
            .src
            .sources
            .try_get(decl.span.file)
            .map_or_default(|f| crate::sema::unit_cache::relative_to(&dir, &f.path.to_path()));

        (name.to_string(), module.name.clone(), file, decl.span.start)
    }

    fn add_context_constant(
        &mut self,
        struct_scope: ScopeId,
        decl: &Arc<ast::Decl>,
        home: ScopeId,
    ) {
        for (index, n) in decl.names.iter().enumerate() {
            let kind = EntityKind::Decl {
                decl: decl.clone(),
                index,
            };
            let id = self.add_entity(struct_scope, n.name, n.span, kind, true);

            self.entity_mut(id).home = home;
        }
    }

    /// Add an `#add_context` met after the Context was laid out, because compile-time code
    /// started before the file declaring it loaded. The member goes after the existing ones, so
    /// their offsets hold, and fits in the room the compile-time context was allocated with; the
    /// bytes of the new member in the live context are set to its default.
    pub fn extend_context(
        &mut self,
        context: TypeId,
        decl: &Arc<ast::Decl>,
        home: ScopeId,
        span: Span,
    ) -> Result<()> {
        let s = self.ty.types.as_struct(context).unwrap();
        let struct_scope = self.ty.struct_asts[&s].scope;

        if decl.kind == ast::DeclKind::Const {
            self.add_context_constant(struct_scope, decl, home);
            return Ok(());
        }

        let before = self.ty.types.struct_info(s).fields.len();

        self.ty
            .struct_asts
            .get_mut(&s)
            .unwrap()
            .extra
            .push((decl.clone(), home));
        self.ty.types.struct_info_mut(s).layout = crate::types::LayoutState::Pending;
        self.ty.default_images.remove(&context);
        self.layout_struct(s, span)?;
        let size = self.ty.types.struct_info(s).size;
        let Some(global) = self.ct.context_global else {
            return Ok(());
        };
        let capacity = self.out.program.globals[global.0 as usize].size;

        if size > capacity {
            return err_help(
                Code::StructContextGottenBigger,
                span,
                format!(
                    "the `Context` would grow to {size} bytes, but compile-time code needs it to fit in {capacity}"
                ),
                "make this `#add_context` member smaller, or declare it before the first `#run` that uses the context",
            );
        }

        let from = self.ty.types.struct_info(s).fields[before..]
            .iter()
            .map(|f| f.offset)
            .min()
            .unwrap_or(size);

        if let Some(image) = self.default_initializer(context, span)? {
            let live = &mut self.out.program.globals[global.0 as usize];

            live.init.resize(size as usize, 0);
            let tail = (from as usize).min(image.bytes.len());

            live.init[tail..image.bytes.len()].copy_from_slice(&image.bytes[tail..]);
            live.relocs
                .extend(image.relocs.iter().filter(|r| r.offset >= from).cloned());
        }

        self.ct
            .interp
            .initialize_global_tail(&self.out.program, global, from)
            .map_err(|t| {
                Box::new(crate::sema::Diagnostic::new(
                    Code::RuntimeTrap,
                    span,
                    t.into_message(),
                ))
            })
    }
}

impl Compiler {
    /// Makes the names of `decl` constants of the struct whose body is `scope`.
    /// A call that stands in a struct body: a macro, whose backticked variables are members of
    /// the struct.
    fn collect_macro_fields(
        &mut self,
        scope: ScopeId,
        stmt: &ast::Stmt,
        span: Span,
        out: &mut Vec<FieldItem>,
    ) -> Result<()> {
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(crate::ir::FuncOrigin::default(), file);

        f.expression_scope = Some(scope);
        f.struct_members = Some(Box::default());
        self.check_stmt(&mut f, scope, stmt)?;

        let members = f.struct_members.take().unwrap_or_default();

        if !members.expanded {
            return err_help(
                Code::StructUnexpectedExpressionBody,
                span,
                "an expression cannot stand alone in a struct body",
                "declare a member as `name: Type;`, or write `using` before a member to bring in its fields",
            );
        }

        // The expansion is never run: a call in it would be dropped without a word.
        if f.b
            .func
            .blocks
            .iter()
            .flat_map(|block| &block.insts)
            .any(|inst| matches!(inst, crate::ir::Inst::Call(_)))
        {
            return err_help(
                Code::StructUnexpectedExpressionBody,
                span,
                "a macro in a struct body cannot call procedures when the program runs",
                "keep the macro to declarations, or call what it needs with `#run`",
            );
        }

        for (inner, decl) in members.fields {
            self.ty.collect_decl_fields(inner, &decl, out)?;
        }

        Ok(())
    }

    pub(super) fn add_struct_constant(&mut self, scope: ScopeId, decl: &Arc<ast::Decl>) {
        for (index, name) in decl.names.iter().enumerate() {
            self.add_entity(
                scope,
                name.name,
                name.span,
                EntityKind::Decl {
                    decl: decl.clone(),
                    index,
                },
                true,
            );
        }
    }
}

impl TypeState {
    pub(super) fn collect_decl_fields(
        &mut self,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
        out: &mut Vec<FieldItem>,
    ) -> Result<()> {
        for name in &decl.names {
            self.field_declarations
                .entry(scope)
                .or_default()
                .insert(name.name, decl.clone());
        }

        out.push(FieldItem::Declaration(scope, decl.clone()));
        Ok(())
    }
}
