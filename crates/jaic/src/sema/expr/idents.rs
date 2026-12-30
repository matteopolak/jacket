//! Identifiers, entities and `#this`: resolving a name to an operand.
use crate::ast::ExprKind as E;
use crate::diagnostics::{Code, Data};
use crate::ide::Recorder;
use crate::ir::Ty;
use crate::sema::calls::LARGE_OVERLOAD_SET;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::scope::{EntityKind, Found, Resolved, ScopeKind};
use crate::sema::{
    Arc, Compiler, Diagnostic, EntityId, PreludeType, ProcId, Result, ScopeId, Span, Sym, TypeId,
    Value, ast, err, procs, scope,
};
use crate::types::{ArrayKind, ProcType, TypeKind};

impl Compiler {
    /// The program's `long double`: `float64` where the two are the same, else the wide type of
    /// the target's format. Compile-time code of a cross build is a different compiler with the
    /// host's format, and its results are converted (`host_import.rs`).
    pub(in crate::sema) fn long_double_type(&mut self) -> TypeId {
        match self.options.long_double() {
            Some(crate::wide_float::WideFloat::Binary128) if self.options.own_long_double => {
                self.ty.types.intern(TypeKind::WideFloat(
                    crate::wide_float::WideFloat::LongBinary128,
                ))
            }
            Some(fmt) => self.ty.types.intern(TypeKind::WideFloat(fmt)),
            None => TypeId::F64,
        }
    }

    /// `#jaic_type name`: a type only jaic has. `long_double` is
    /// the target C compiler's `long double`: `float64` where the two are the same, `float128`
    /// where it is binary128, else the x87 format.
    pub(super) fn jaic_type(&mut self, operand: Option<&ast::Expr>, span: Span) -> Result<TypeId> {
        let name = match operand.map(|e| &e.kind) {
            Some(E::Ident(name)) => name.as_str(),
            _ => {
                return err(
                    Code::JaicTypeExpects,
                    span,
                    "`#jaic_type` expects a name, as in `#jaic_type long_double`",
                );
            }
        };

        match name {
            "long_double" => Ok(self.long_double_type()),
            other => crate::sema::err_help(
                Code::UnknownJaicExtension,
                span,
                format!("unknown jaic extension type `{other}`"),
                "the only jaic extension type is `long_double`",
            ),
        }
    }

    /// `ifx c then a else { stmts; value }`: a block's value is its last expression.
    pub(super) fn check_block_value(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        block: &ast::Block,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let Some((
            ast::Stmt {
                kind: ast::StmtKind::Expr(last),
                ..
            },
            rest,
        )) = block.stmts.split_last()
        else {
            return crate::sema::err_help(
                Code::BlockUsedValue,
                span,
                "a block used as a value must end in an expression",
                "end the block with the expression that gives its value, such as `{ x := 1; x + 1 }`",
            );
        };
        let inner = self.new_block_scope(scope, span);
        let depth = f.mark_defers(Some(inner));
        let saved_checks = f.checks_off;

        // `#no_abc expr` is a block of that expression with the checks off.
        f.checks_off = saved_checks.with(block.checks_off);
        let checked = self
            .check_block_stmts(f, inner, rest)
            .and_then(|()| self.check_expr(f, inner, last, expected));

        f.checks_off = saved_checks;
        let mut op = checked?;

        if f.defers.len() > depth.position() {
            // Deferred code runs after the value is computed.
            if !matches!(op, Operand::Void) {
                let op_settled = self.settle_untyped(op, expected);
                let ty = op_settled.ty();
                let (_, v) = self.rvalue(f, op_settled, span)?;

                op = Operand::Value {
                    ty,
                    val: v,
                };
            }

            self.emit_defers(f, depth.position(), span)?;
        }

        f.truncate_defers(depth.position());
        Ok(op)
    }

    /// Whether the variable path `expr` (`a.b.c`) starts at a runtime local of an enclosing procedure.
    pub(in crate::sema) fn path_starts_at_outer_local(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<bool> {
        let Some(root) = super::constant_paths::path_root(expr) else {
            return Ok(false);
        };
        let E::Ident(name) = &root.kind else {
            return Ok(false);
        };

        Ok(match self.lookup(scope, *name)?.as_slice() {
            [id] => matches!(
                self.entity(*id).kind,
                EntityKind::Local { depth, .. } if depth != self.scope(scope).proc_depth
            ),
            _ => false,
        })
    }

    /// The type of `expr` if it names a runtime local of an enclosing procedure.
    pub(in crate::sema) fn outer_local_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        let E::Ident(name) = &expr.kind else {
            return Ok(None);
        };
        let found = match self.lookup(scope, *name)?.as_slice() {
            [id] => match self.entity(*id).kind {
                EntityKind::Local {
                    ty,
                    depth,
                    ..
                } if depth != self.scope(scope).proc_depth => Some((*id, ty)),
                _ => None,
            },
            _ => None,
        };

        if let Some((id, ty)) = found {
            // The name is a use of the local, as it is when `type_of` checks it as an expression.
            self.ide_note_entity_use(expr.span, id, ty);
        }

        Ok(found.map(|(_, ty)| ty))
    }

    /// Evaluate a type expression inside a body.
    pub fn eval_type_in(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<TypeId> {
        let op = self.check_expr(f, scope, expr, Some(TypeId::TYPE))?;

        if let Operand::Value {
            ty: TypeId::TYPE, ..
        }
        | Operand::Place {
            ty: TypeId::TYPE, ..
        } = op
        {
            return err(
                Code::TypeMustKnown,
                expr.span,
                "type must be known at compile time",
            );
        }

        self.operand_as_type(op, expr.span)
    }

    pub(in crate::sema) fn check_ident(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<Operand> {
        let mut found = self.check_name(f, scope, scope, name, span)?;

        // Compile-time code earlier in this body may have added the name
        // (`add_build_string` in a macro): the source is loaded now, not after the body.
        if found.is_none() && self.pull_workspace_sources()? {
            found = self.check_name(f, scope, scope, name, span)?;
        }

        match found {
            Some(op) => Ok(op),
            // The older spelling of `#Context`. A `Context` declared in scope was found above.
            None if name.as_str() == "Context" => Ok(Operand::Type(self.context_type(span)?)),
            None => match self.anonymous_enum_with_member(scope, name)? {
                Some(t) => self.member_access(f, ScopeId(0), Operand::Type(t), name, span),
                None => Err(self.unknown_identifier(scope, name, span).into()),
            },
        }
    }

    /// The error for `name`, which nothing in `scope` declares. The help for a name that is a
    /// member of an enum is added where the error is reported (`with_name_suggestion`).
    fn unknown_identifier(&self, scope: ScopeId, name: Sym, span: Span) -> Diagnostic {
        // `x := return;`: a statement's own word, that no declaration took as its name.
        if matches!(
            name.as_str(),
            "if" | "then"
                | "else"
                | "case"
                | "for"
                | "while"
                | "break"
                | "continue"
                | "return"
                | "remove"
                | "defer"
                | "push_context"
                | "using"
        ) {
            return Diagnostic::new(
                Code::UnknownIdentifier,
                span,
                format!("`{name}` is a keyword, not a value"),
            );
        }

        let mut error = Diagnostic::new(
            Code::UnknownIdentifier,
            span,
            format!("unknown identifier `{name}`"),
        )
        .with_data(Data::Scope(scope.0));

        // It is declared under an `#if` that failed: that failure is the cause.
        if let Some(cause) = self.waiting_on(scope, name) {
            error.notes.push((
                cause.span,
                format!(
                    "`{name}` is declared under an `#if` that failed here: {}",
                    cause.message
                ),
            ));
        }

        error
    }

    /// `e` with its bare member names written as `.NAME`, when it is one (`READ`) or flag
    /// arithmetic on them only (`READ | ~WRITE`), the shape of `.READ | ~.WRITE`, which
    /// overloads take as one deferred argument.
    fn bare_flags_expr(
        &mut self,
        scope: ScopeId,
        e: &ast::Expr,
        procs: &[ProcId],
    ) -> Result<Option<ast::Expr>> {
        match &e.kind {
            E::Ident(_) => self.bare_argument(scope, e, None, procs),
            E::Unary(ast::UnOp::BitNot, x) => {
                let Some(x) = self.bare_flags_expr(scope, x, procs)? else {
                    return Ok(None);
                };

                Ok(Some(ast::Expr {
                    kind: E::Unary(ast::UnOp::BitNot, Box::new(x)),
                    ..e.clone()
                }))
            }
            E::Binary(op @ (ast::BinOp::BitOr | ast::BinOp::BitAnd | ast::BinOp::BitXor), a, b) => {
                let (Some(a), Some(b)) = (
                    self.bare_flags_expr(scope, a, procs)?,
                    self.bare_flags_expr(scope, b, procs)?,
                ) else {
                    return Ok(None);
                };

                Ok(Some(ast::Expr {
                    kind: E::Binary(*op, Box::new(a), Box::new(b)),
                    ..e.clone()
                }))
            }
            _ => Ok(None),
        }
    }

    /// `args` with each bare member name (see `bare_member_expr`) written as `.NAME`, or `None`
    /// when no argument is one. `procs` are the procedures called.
    pub(in crate::sema) fn bare_member_args(
        &mut self,
        scope: ScopeId,
        procs: &[ProcId],
        args: &[ast::Arg],
    ) -> Result<Option<Vec<ast::Arg>>> {
        let mut spelled: Option<Vec<ast::Arg>> = None;

        for (i, arg) in args.iter().enumerate() {
            if let Some(value) = self.bare_flags_expr(scope, &arg.value, procs)? {
                spelled.get_or_insert_with(|| args.to_vec())[i].value = value;
            }
        }

        Ok(spelled)
    }

    /// Evaluate the parameter types of `procs` that are written as a name (`m: Mode`).
    fn evaluate_named_param_types(&mut self, procs: &[ProcId]) {
        for &proc in procs {
            let scope = self.proc(proc).scope;
            let header = self.proc(proc).lit.header.clone();

            for ty in header.params.iter().filter_map(|p| p.ty.as_ref()) {
                if matches!(ty.kind, E::Ident(_) | E::Member(..)) {
                    // A name that is no type here is reported when the call is checked.
                    let _ = self.eval_type(scope, ty);
                }
            }
        }
    }

    /// Whether `ty`, when it is an enum, has a member `name`.
    fn enum_with_member(&mut self, ty: Option<TypeId>, name: Sym) -> Result<bool> {
        match ty {
            Some(t) if matches!(self.ty.types.kind(t), TypeKind::Enum(_)) => {
                self.type_has_member(t, name)
            }
            _ => Ok(false),
        }
    }

    /// `.NAME` for the expression `e` written as the bare name `NAME`, when nothing in scope is
    /// called `NAME` and `NAME` is a member of the enum `wanted`. Without `wanted` (a call
    /// argument whose overloads, or a comparison whose other side, decide the type) some enum
    /// has to have such a member. The result is checked as `.NAME` is; a name that fits the
    /// type it gets is then reported as an unknown identifier.
    pub(in crate::sema) fn bare_member_expr(
        &mut self,
        scope: ScopeId,
        e: &ast::Expr,
        wanted: Option<TypeId>,
    ) -> Result<Option<ast::Expr>> {
        self.bare_argument(scope, e, wanted, &[])
    }

    /// `bare_member_expr` for an argument of a call to `procs`. An enum that only their
    /// parameters name may not have been made yet, so an undeclared name makes those types first.
    fn bare_argument(
        &mut self,
        scope: ScopeId,
        e: &ast::Expr,
        wanted: Option<TypeId>,
        procs: &[ProcId],
    ) -> Result<Option<ast::Expr>> {
        let E::Ident(name) = &e.kind else {
            return Ok(None);
        };

        if !matches!(self.lookup_full(scope, *name)?, Found::Entities(ids) if ids.is_empty()) {
            return Ok(None);
        }

        self.evaluate_named_param_types(procs);

        let member = match wanted {
            Some(t) => self.enum_with_member(Some(t), *name)?,
            None => self
                .ty
                .types
                .enums
                .iter()
                .any(|info| info.members.iter().any(|(n, _)| n == name)),
        };

        // A member of an anonymous enum variable's type is a name of its own
        // (`anonymous_enum_with_member`) where nothing says which enum is wanted.
        if !member || (wanted.is_none() && self.anonymous_enum_with_member(scope, *name)?.is_some())
        {
            return Ok(None);
        }

        Ok(Some(ast::Expr {
            kind: E::InferredMember(ast::Ident {
                name: *name,
                span: e.span,
            }),
            span: e.span,
            parens: e.parens,
        }))
    }

    /// `scope.name` for a `Scope` value: `name` resolved as an identifier written in `target`
    /// would be, searching the scopes around it. The result is used from `at`, so a local of
    /// another procedure is out of reach there.
    pub(in crate::sema) fn scope_member(
        &mut self,
        f: &mut FnCtx,
        at: ScopeId,
        target: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<Operand> {
        if let Some(op) = self.check_name(f, target, at, name, span)? {
            return Ok(op);
        }

        Err(Box::new(
            Diagnostic::new(
                Code::ScopeMemberUnknown,
                span,
                format!("`{name}` is not declared in the given `Scope` or any scope enclosing it"),
            )
            .with_help(format!(
                "searched, innermost first: {}",
                self.describe_scope_chain(target)
            ))
            .with_data(Data::Scope(target.0)),
        ))
    }

    /// The scopes a lookup from `scope` searches, innermost first, as a reader names them.
    fn describe_scope_chain(&self, scope: ScopeId) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut current = Some(scope);

        while let Some(sid) = current {
            let s = self.scope(sid);
            let part = match (s.kind, s.proc) {
                (ScopeKind::Macro, Some(p)) => format!("the expansion of `{}`", self.proc(p).name),
                (ScopeKind::Proc, Some(p)) => format!("the body of `{}`", self.proc(p).name),
                (ScopeKind::Macro | ScopeKind::Proc, None) => "a procedure body".into(),
                (ScopeKind::Block, _) => "a block".into(),
                (ScopeKind::Struct(t), _) => format!("struct `{}`", self.ty.types.name(t)),
                (ScopeKind::StructParams, _) => "struct parameters".into(),
                (ScopeKind::File, _) => match s.file {
                    Some(file) => {
                        let path = self.src.sources.get(file).path.to_path();

                        match path.file_name() {
                            Some(name) => format!("file `{}`", name.to_string_lossy()),
                            None => "a file".into(),
                        }
                    }
                    None => "a file".into(),
                },
                (ScopeKind::Module, _) => {
                    match self.ns.modules[s.module.0 as usize].name.as_str() {
                        "" => "the program's module".into(),
                        name => format!("module `{name}`"),
                    }
                }
                (ScopeKind::Root, _) => "the builtins".into(),
            };

            // Nested blocks read as one step.
            if parts.last() != Some(&part) || part != "a block" {
                parts.push(part);
            }

            current = s.parent;
        }

        parts.join(", ")
    }

    /// Resolves `name` from `lookup` into an operand used from `at`, or `None` when nothing
    /// there declares it. An identifier is looked up and used in the same scope.
    fn check_name(
        &mut self,
        f: &mut FnCtx,
        lookup: ScopeId,
        at: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<Operand>> {
        // Only the type is wanted, so the address is never used.
        let type_only_field = |c: &mut Self, f: &mut FnCtx| -> Result<Option<Operand>> {
            if !f.type_only {
                return Ok(None);
            }

            Ok(c.struct_field_type(lookup, name, span)?
                .map(|ty| Operand::Place {
                    ty,
                    addr: f.b.iconst(Ty::Ptr, 0),
                }))
        };

        if let Some(op) = type_only_field(self, f)? {
            return Ok(Some(op));
        }

        match self.lookup_full(lookup, name)? {
            Found::Using(entry, member) => {
                // A member brought in by `using` names the variable it is read through.
                if let Some(entity) = entry.place_entity() {
                    self.ide_note_use(entity);
                    self.marks_named(span, &[entity]);
                }

                let providers = self.ambiguous_using_providers(lookup, member)?;

                if !providers.is_empty() {
                    return Err(self.ambiguous_using_member(member, span, &providers));
                }

                let place = match &entry {
                    scope::UsingEntry::Place {
                        ty, ..
                    } => Some(*ty),
                    _ => None,
                };
                let op = self.using_member(f, at, entry, member, span)?;

                // `name` stands for `value.name`: hover and go to definition treat it as the field.
                if let Some(ty) = place {
                    self.ide_note_member_use(span, ty, member);
                    self.ed.named_using_member(member);
                }

                Ok(Some(op))
            }
            Found::Entities(ids) if ids.is_empty() => type_only_field(self, f),
            Found::Entities(ids) => {
                self.warn_deprecated_names(&ids, name, span);

                let op = self.entities_operand(f, at, &ids, span);

                // A name whose declaration failed (a `#run` that asserted) still names it, so it
                // is colored and navigable as it is when the declaration succeeds.
                if op.is_err()
                    && let [id] = ids[..]
                {
                    self.ide_note_entity_use(span, id, TypeId::COMPILE_TIME);
                }

                self.ed.named(span, &ids);
                self.marks_named(span, &ids);
                op.map(Some)
            }
        }
    }

    /// Resolve a lexical field type without requesting the containing struct's offsets.
    pub(in crate::sema) fn struct_field_type(
        &mut self,
        scope: ScopeId,
        name: Sym,
        use_span: Span,
    ) -> Result<Option<TypeId>> {
        let mut s = Some(scope);

        while let Some(sid) = s {
            if self.scope_names(sid, name).is_some() {
                return Ok(None);
            }

            if let Some(decl) = self
                .ty
                .field_declarations
                .get(&sid)
                .and_then(|fields| fields.get(&name))
                .cloned()
            {
                let ty = self.resolve_field_decl_type(sid, &decl)?;
                let declared = decl.names.iter().find(|n| n.name == name).unwrap().span;

                self.ide_note_named_field(use_span, name, declared, ty);

                return Ok(Some(ty));
            }

            if let Some(ty) = self.declared_promoted_field_type(sid, name, use_span)? {
                return Ok(Some(ty));
            }

            s = self.scope(sid).parent;
        }

        Ok(None)
    }

    /// The type a constant named by `expr` would have if its `#run` had not failed, following
    /// constants that alias it (`alias :: registered;`) and the fields of one
    /// (`registered.tags`) up to `depth` steps. Editor only.
    pub(crate) fn failed_run_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        depth: u32,
    ) -> Option<TypeId> {
        match &expr.kind {
            E::Run {
                ..
            } => self.ed.failed_run_type(expr.span),
            E::Ident(name) if depth > 0 => {
                let Ok(Found::Entities(ids)) = self.lookup_full(scope, *name) else {
                    return None;
                };
                let [id] = ids[..] else {
                    return None;
                };
                let entity = self.entity(id);
                let EntityKind::Decl {
                    decl, ..
                } = &entity.kind
                else {
                    return None;
                };

                if decl.kind != ast::DeclKind::Const || decl.names.len() != 1 {
                    return None;
                }

                let (decl, home) = (decl.clone(), entity.home);
                self.failed_run_type(home, decl.value.get()?, depth - 1)
            }
            E::Member(base, member) if depth > 0 => {
                let mut ty = self.failed_run_type(scope, base, depth - 1)?;

                while let Some(p) = self.ty.types.pointee(ty) {
                    ty = p;
                }

                let s = self.ty.types.as_struct(self.ty.types.repr(ty))?;
                let fields = &self.ty.types.struct_info(s).fields;

                fields
                    .iter()
                    .find(|f| f.name == Some(member.name))
                    .map(|f| f.ty)
            }
            _ => None,
        }
    }

    /// The operand for a name that more than one import declares as something other than a
    /// procedure: the one type or constant when every declaration names it (an alias beside the
    /// original), otherwise an ambiguity error that points at each declaration.
    fn rival_declarations_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        ids: &[EntityId],
        span: Span,
    ) -> Result<Operand> {
        let mut first: Option<Meaning> = None;
        let mut same = true;

        for &id in ids {
            let meaning = match self.resolve_entity(id)? {
                Resolved::Const {
                    value,
                    ty,
                } => Meaning::Constant(value, ty),
                Resolved::Module(module) => Meaning::Module(module),
                Resolved::Global {
                    storage: crate::ir::Storage::Foreign(foreign),
                    ty,
                } => {
                    let foreign = &self.out.program.foreigns[foreign.0 as usize];

                    // Each `#library` declaration is its own entry, so libraries compare by what
                    // they name; the folder only matters for a path relative to the file.
                    let library = foreign.library.map(|l| {
                        let l = &self.out.program.libraries[l];

                        let folder = if l.system {
                            ""
                        } else {
                            l.base_dir.as_str()
                        };

                        (l.name.clone(), l.system, folder.to_string())
                    });

                    Meaning::Foreign(foreign.symbol.clone(), library, ty)
                }
                _ => {
                    same = false;
                    continue;
                }
            };

            match &first {
                Some(earlier) if !earlier.is_same_as(&meaning) => same = false,
                Some(_) => {}
                None => first = Some(meaning),
            }
        }

        if same {
            return self.entity_operand(f, scope, ids[0], span);
        }

        let name = self.entity(ids[0]).name;
        let mut d = Diagnostic::new(
            Code::AmbiguousMoreOne,
            span,
            format!("`{name}` is ambiguous: more than one imported module declares it"),
        );

        for &id in ids {
            let at = self.entity(id).span;

            if at != Span::NONE {
                d = d.with_note(at, format!("`{name}` is declared here"));
            }
        }

        Err(Box::new(d.with_help(
            "name the module the one you mean comes from (`M :: #import \"M\";`, then `M.{name}`)"
                .replace("{name}", name.as_str()),
        )))
    }

    /// Returns what the entities `ids`, all found for one name, denote. If they are all locals, the newest one wins (a macro's backtick redeclaration shadows its parameter). Procedures form an overload set, and overloads with identical parameter types are rejected. Any other mix fails with `DeclaredMoreOnce`.
    pub fn entities_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        ids: &[EntityId],
        span: Span,
    ) -> Result<Operand> {
        // A macro's backtick declaration reusing a parameter's name shadows the parameter: the
        // newest local is the one the rest of the body means.
        if ids.len() > 1
            && ids
                .iter()
                .all(|&id| matches!(self.entity(id).kind, EntityKind::Local { .. }))
        {
            return self.entity_operand(f, scope, ids[ids.len() - 1], span);
        }

        // A large set means the same procedures every time it is named, and has passed the checks
        // below.
        if ids.len() >= LARGE_OVERLOAD_SET
            && let Some(procs) = self.caches.set_procs.get(ids)
        {
            return Ok(Operand::Procs(procs.to_vec()));
        }

        if ids.len() > 1 && !ids.iter().all(|&id| self.overloadable_or_alias(id)) {
            return self.rival_declarations_operand(f, scope, ids, span);
        }

        if ids.len() > 1 || self.entity_is_overloadable(ids[0]) {
            let mut procs = Vec::with_capacity(ids.len());

            for &id in ids {
                match self.resolve_entity(id)? {
                    Resolved::Proc(p) => procs.push(p),
                    Resolved::Const {
                        value: Value::Proc(p),
                        ..
                    } => procs.push(p),
                    Resolved::ProcSet(set) => procs.extend(set),
                    _ => {
                        if ids.len() == 1 {
                            return self.entity_operand(f, scope, id, span);
                        }

                        let name = self.entity(id).name;
                        let mut d = Diagnostic::new(
                            Code::InternalError,
                            span,
                            format!("internal compiler error: `{name}` is declared more than once"),
                        );

                        for &other in ids {
                            let at = self.entity(other).span;

                            if at != Span::NONE {
                                d = d.with_note(at, format!("`{name}` is declared here"));
                            }
                        }

                        return Err(Box::new(d));
                    }
                }
            }

            if ids.len() > 1 {
                self.check_identical_overloads(ids)?;
            }

            if ids.len() >= LARGE_OVERLOAD_SET && self.ns.overload_sets_checked.contains(ids) {
                self.caches.set_procs.insert(ids, procs.clone().into());
            }

            return Ok(Operand::Procs(procs));
        }

        self.entity_operand(f, scope, ids[0], span)
    }

    pub(in crate::sema) fn entity_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        id: EntityId,
        span: Span,
    ) -> Result<Operand> {
        if self.pr.discard_params.contains(&id) {
            return err(
                Code::DiscardParameter,
                span,
                format!(
                    "`{}` is a #discard parameter and cannot be used in the procedure",
                    self.entity(id).name
                ),
            );
        }

        match self.entity(id).kind.clone() {
            EntityKind::Local {
                ty,
                addr,
                depth,
            } => {
                if let Some((value, ty)) = self.pr.const_macro_params.get(&id).cloned() {
                    if let Value::Type(t) = value {
                        return Ok(Operand::Type(t));
                    }

                    return Ok(Operand::Const {
                        ty,
                        value,
                        untyped: false,
                        origin: Origin::Computed,
                    }
                    .with_callable(self.pr.callable_entities.get(&id).cloned()));
                }

                if depth != self.scope(scope).proc_depth {
                    if let Some((value, ty)) = self.pr.local_consts.get(&id).cloned() {
                        return Ok(Operand::Const {
                            ty,
                            value,
                            untyped: false,
                            origin: Origin::Computed,
                        }
                        .with_callable(self.pr.callable_entities.get(&id).cloned()));
                    }

                    if f.type_only {
                        // `type_of(local.*)` at compile time: the address is never used.
                        let addr = f.b.iconst(Ty::Ptr, 0);

                        return Ok(Operand::Place {
                            ty,
                            addr,
                        });
                    }

                    let entity = self.entity(id);
                    let (name, declared) = (entity.name, entity.span);
                    let mut error = Diagnostic::new(
                        Code::LocalNotAccessible,
                        span,
                        if f.compile_time {
                            format!(
                                "cannot use local `{name}` in a compile-time expression: its value is only known at runtime"
                            )
                        } else {
                            format!("cannot access local `{name}` of an enclosing procedure")
                        },
                    );

                    if f.compile_time {
                        error = error.with_data(Data::Local(id.0));
                    }

                    if f.compile_time
                        && matches!(
                            self.ty.types.kind(ty),
                            TypeKind::Array { elem, kind: ArrayKind::View } if *elem == TypeId::CODE
                        )
                    {
                        error = error.with_help(format!(
                            "a `Code` only exists while compiling: declare the parameter `${name}: ..Code`"
                        ));
                    }

                    if declared != Span::NONE {
                        error = error.with_note(declared, format!("`{name}` is declared here"));
                    }

                    if let Some(&call) = self.ns.macro_declared.get(&id) {
                        let note = format!("the macro that declares `{name}` is expanded here");

                        error = error.with_note(call, note);
                    }

                    return Err(Box::new(error));
                }

                return Ok(Operand::Place {
                    ty,
                    addr,
                }
                .with_callable(self.pr.callable_entities.get(&id).cloned()));
            }
            EntityKind::Builtin(scope::Builtin::Proc(p)) => return Ok(Operand::Builtin(p)),
            _ => {}
        }

        let resolved = self.resolve_entity(id)?;

        self.out.use_runtime_storage_entity(f, id);
        Ok(match resolved {
            Resolved::Const {
                value: Value::Type(t),
                ..
            } => Operand::Type(t),
            Resolved::Const {
                value: Value::Proc(p),
                ..
            } => Operand::Procs(vec![p]),
            Resolved::Const {
                value,
                ty,
            } => {
                let origin = self.constant_origin(id, &value)?;

                Operand::Const {
                    ty,
                    value,
                    untyped: self.entity(id).untyped_const,
                    origin,
                }
            }
            Resolved::Proc(p) => Operand::Procs(vec![p]),
            Resolved::ProcSet(set) => Operand::Procs(set),
            Resolved::Global {
                storage,
                ty,
            } => {
                if let Some(what) = f.constant_only
                    && !f.type_only
                {
                    let name = self.entity(id).name;

                    return err(
                        Code::ExpectedConstantFoundVariable,
                        span,
                        format!("{what}, but `{name}` is a variable"),
                    );
                }

                let addr = f.b.storage_addr(storage);
                let parameters = if matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) {
                    self.callable_entity_parameters(id)?
                } else {
                    None
                };

                Operand::Place {
                    ty,
                    addr,
                }
                .with_callable(parameters)
            }
            Resolved::Module(m) => Operand::Module(m),
            Resolved::Library(l) => Operand::Library(l),
            Resolved::PolyStruct(p) => Operand::PolyStruct(p),
        })
    }

    pub(super) fn check_inferred_member(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        name: &ast::Ident,
        expected: Option<TypeId>,
        bare: bool,
    ) -> Result<Operand> {
        // A bare name (see `bare_member_expr`) that is no member of the type wanted is no
        // `.NAME` the reader wrote: it is a name nothing declares.
        if bare && !self.enum_with_member(expected, name.name)? {
            return Err(self.unknown_identifier(scope, name.name, name.span).into());
        }

        let Some(t) = expected else {
            return Err(Box::new(
                Diagnostic::new(Code::CannotInferType,
                    name.span,
                    format!("cannot infer the type of `.{}` here", name.name),
                )
                .with_help(format!(
                    "nothing here says which type declares `{0}`: write `Type.{0}` with the enum or struct that does",
                    name.name
                )),
            ));
        };

        if self.ed.is_live() && self.ide_wants_pub(name.span.file) {
            self.ed.inferred(name.span, t);
        }

        // Allow pointer-to-enum targets? No: enums only, but look through distinct.
        match self.ty.types.kind(t).clone() {
            TypeKind::Enum(_) | TypeKind::Struct(_) => {
                let result =
                    self.member_access(f, ScopeId(0), Operand::Type(t), name.name, name.span);

                if result.is_ok() {
                    self.ide_note_member_use(name.span, t, name.name);
                }

                result
            }
            _ => Err(Box::new(
                Diagnostic::new(Code::CannotInferType2,
                    name.span,
                    format!(
                        "cannot infer `.{}` for type {}",
                        name.name,
                        self.ty.types.name(t)
                    ),
                )
                .with_help(format!(
                    "only an enum or struct type has members to look `.{0}` up in: write `Type.{0}` with the type that declares it",
                    name.name
                )),
            )),
        }
    }

    /// The error for reading `Struct.field`, which has no value without an instance.
    pub(in crate::sema) fn member_without_instance(
        &self,
        ty: TypeId,
        name: Sym,
        span: Span,
    ) -> Diagnostic {
        let owner = self.ty.types.name(ty);

        Diagnostic::new(
            Code::MemberWithoutInstance,
            span,
            format!("`{name}` is a member of `{owner}`, not a constant: it has no value here"),
        )
        .with_help(format!(
            "read it from a value of `{owner}`, or write `type_of({owner}.{name})` for its type"
        ))
    }

    /// Is `name` a field (not a constant) of struct type `ty`? Reading one needs a value.
    pub(super) fn names_field(&mut self, ty: TypeId, name: Sym) -> Result<bool> {
        Ok(self.ty.types.as_struct(ty).is_some()
            && self.struct_constant(ty, name)?.is_none()
            && self.find_member(ty, name, Span::NONE)?.is_some())
    }

    /// `local.CONSTANT` where `local` belongs to an enclosing procedure: compile-time code
    /// (an `#insert` procedure) may read a constant member of the local's struct type,
    /// since that needs the type but not the value.
    pub(super) fn enclosing_local_constant(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        member: &ast::Ident,
    ) -> Result<Option<Operand>> {
        let E::Ident(name) = &base.kind else {
            return Ok(None);
        };
        let Ok(ids) = self.lookup(scope, *name) else {
            return Ok(None);
        };
        let [id] = ids[..] else {
            return Ok(None);
        };

        self.outer_local_constant(f, scope, id, member.name, member.span)
    }

    /// A constant member (`N` of `Box(N: int)`, a `::` declaration) of the struct type of
    /// local `id`, when `id` belongs to an enclosing procedure. Code nested in a procedure
    /// (`#run`, `#insert`) has its own frame, so it can read only what the type holds.
    pub(in crate::sema) fn outer_local_constant(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        id: EntityId,
        member: Sym,
        span: Span,
    ) -> Result<Option<Operand>> {
        let EntityKind::Local {
            ty,
            depth,
            ..
        } = self.entity(id).kind.clone()
        else {
            return Ok(None);
        };

        if depth == self.scope(scope).proc_depth {
            return Ok(None);
        }

        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        if self.ty.types.as_struct(ty).is_none() || self.names_field(ty, member)? {
            return Ok(None);
        }

        Ok(self
            .member_access(f, scope, Operand::Type(ty), member, span)
            .ok()
            .filter(|op| {
                matches!(
                    op,
                    Operand::Const { .. } | Operand::Type(_) | Operand::Procs(_)
                )
            }))
    }

    /// `#this`: the innermost enclosing struct type or, inside a procedure body, the procedure;
    /// outside both, the module the code is in.
    pub(super) fn check_this(&mut self, scope: ScopeId, span: Span) -> Result<Operand> {
        self.check_this_in(scope, span, true)
    }

    /// [`Self::check_this`], optionally leaving out the module as an answer: a macro defined at
    /// file level looks for the struct or procedure it expands into before it names its module.
    pub(super) fn check_this_in(
        &mut self,
        scope: ScopeId,
        span: Span,
        module: bool,
    ) -> Result<Operand> {
        let mut s = Some(scope);

        while let Some(sid) = s {
            match self.scope(sid).kind {
                ScopeKind::Struct(t) => return Ok(Operand::Type(t)),
                ScopeKind::Proc => {
                    if let Some(p) = self.scope(sid).proc {
                        return Ok(Operand::Procs(vec![p]));
                    }
                }
                ScopeKind::Module | ScopeKind::File if module => {
                    return Ok(Operand::Module(self.scope(sid).module));
                }
                _ => {}
            }

            s = self.scope(sid).parent;
        }

        err(
            Code::InternalError,
            span,
            "internal compiler error: `#this` found no module, struct or procedure around it",
        )
    }

    pub(super) fn proc_type_from_header(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        header: &ast::ProcHeader,
    ) -> Result<TypeId> {
        procs::validate_variadic_header(header)?;
        // `#cpp_method` procedures use the C calling convention with the object as first argument.
        let c_call = header.uses_c_abi();
        let mut params = Vec::new();
        let mut variadic = None;
        let mut c_varargs = false;

        for p in &header.params {
            // `(s: string, start := 0) -> s64`: a parameter may take its default's type.
            let ty = match (&p.ty, &p.default) {
                (Some(t), _) => self.eval_type_in(f, scope, t)?,
                (None, Some(d)) if let Some(ty) = self.caller_default_type(d)? => ty,
                (None, Some(d)) => {
                    let op = self.check_expr_no_emit(scope, d)?;
                    let ty = self.settle_untyped(op, None).ty();

                    // `user := null` declares a `*void`, as `p := null;` does.
                    if ty == TypeId::NULL {
                        self.ty.types.pointer(TypeId::VOID)
                    } else {
                        ty
                    }
                }
                (None, None) => {
                    return err(
                        Code::InternalError,
                        p.span,
                        "internal compiler error: a procedure type parameter has no type",
                    );
                }
            };

            if let Some(name) = &p.name
                && self.ed.is_live()
            {
                self.ide_note_param_name(name.span, name.name, ty);
            }

            if p.variadic {
                if c_call {
                    c_varargs = true;
                    continue;
                }

                variadic = Some(params.len());
                params.push(self.ty.types.array(ty, ArrayKind::View));
            } else {
                params.push(ty);
            }
        }

        let mut returns = Vec::new();

        for r in &header.returns {
            let Some(rt) = &r.ty else {
                return err(
                    Code::InternalError,
                    r.span,
                    "internal compiler error: a procedure type result has no type",
                );
            };
            let t = self.eval_type_in(f, scope, rt)?;

            if let Some(name) = r.name {
                self.ide_note_param_name(name.span, name.name, t);
            }

            if t != TypeId::VOID || header.returns.len() > 1 {
                returns.push(t);
            }
        }

        if c_call && returns.len() > 1 {
            return err(
                Code::ProcMust,
                header.span,
                format!(
                    "a C procedure returns {} values, but the C calling convention returns one",
                    returns.len()
                ),
            );
        }

        let ty = self.ty.types.intern(TypeKind::Proc(Arc::new(ProcType {
            params,
            returns,
            variadic,
            c_varargs,
            c_call,
            no_context: c_call || header.flags.no_context(),
            non_pod_return: header.flags.cpp_return_type_is_non_pod(),
            cpp_method: header.flags.cpp_method(),
        })));
        Ok(ty)
    }

    /// `#location` / `#caller_location` as a `Source_Code_Location` constant.
    pub fn location_operand(&mut self, f: &mut FnCtx, span: Span) -> Result<Operand> {
        let ty = self.preload_type(PreludeType::SourceCodeLocation, span)?;
        let file = self.src.sources.get(span.file);
        let (line, col) = file.line_col(span.start);
        let path = file.path.to_string();
        let _ = f;
        let value = self.build_location_value(ty, &path, line as i64, col as i64, span)?;

        Ok(Operand::Const {
            ty,
            value,
            untyped: false,
            origin: Origin::Computed,
        })
    }

    /// Returns the type `ty` that `Preload` declares. Fails with `PreloadMissingDeclaration` when there is no `Preload`, when it lacks the name, or when the name is not a type.
    pub fn preload_type(&mut self, ty: PreludeType, span: Span) -> Result<TypeId> {
        let name = ty.name();
        let Some(preload) = self.ns.preload else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("`{name}` requires Preload"),
            );
        };
        let ids = self.module_declarations(preload, Sym::intern(name))?;
        let Some(&id) = ids.first() else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("Preload does not define `{name}`"),
            );
        };

        match self.resolve_entity(id)? {
            Resolved::Const {
                value: Value::Type(t),
                ..
            } => Ok(t),
            _ => err(
                Code::PreloadMissingDeclaration,
                span,
                format!("Preload's `{name}` is not a type"),
            ),
        }
    }
}

/// What a name that more than one import declares stands for, when two declarations can be the
/// one thing: a scalar, string or type constant, or a module.
enum Meaning {
    Constant(Value, TypeId),
    Module(crate::sema::ModuleId),
    /// A variable of a foreign library, by symbol, library and type: two declarations of it
    /// are one variable.
    Foreign(String, Option<(String, bool, String)>, TypeId),
}

impl Meaning {
    /// Do the two stand for the same thing? Aggregates and the like compare as different, so
    /// a name for one is its own.
    fn is_same_as(&self, other: &Meaning) -> bool {
        match (self, other) {
            (Meaning::Module(a), Meaning::Module(b)) => a == b,
            (Meaning::Foreign(a, la, ta), Meaning::Foreign(b, lb, tb)) => {
                a == b && la == lb && ta == tb
            }
            (Meaning::Constant(a, ta), Meaning::Constant(b, tb)) if ta == tb => match (a, b) {
                (Value::Int(a), Value::Int(b)) => a == b,
                (Value::Float(a, _), Value::Float(b, _)) => a.to_bits() == b.to_bits(),
                (Value::Bool(a), Value::Bool(b)) => a == b,
                (Value::String(a), Value::String(b)) => a == b,
                (Value::Type(a), Value::Type(b)) => a == b,
                _ => false,
            },
            _ => false,
        }
    }
}
