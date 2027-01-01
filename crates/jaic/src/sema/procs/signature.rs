//! Creating procedures and building their signatures and types.
use super::model::{ParamInfo, ProcInfo, Signature, has_poly, validate_variadic_header};
use crate::ast::walk::{Node, walk_node};
use crate::diagnostics::Code;
use crate::ide::{Owner, Recorder};
use crate::lang_items::PreludeType;
use crate::sema::SourceState;
use crate::sema::err_help;
use crate::sema::lower::Operand;
use crate::sema::scope::{EntityKind, Resolved, ScopeKind};
use crate::sema::{
    Arc, Compiler, Diagnostic, EntityId, ProcId, Result, ScopeId, Span, Sym, TypeId, Value, ast,
    err, ir, value,
};
use crate::types::{ArrayKind, ProcType, TypeKind};

impl Compiler {
    /// Adds a procedure record for `lit`, defined in `scope`, and returns its id. The record has no signature, target or body yet. A `#program_export` procedure is also listed in `ProcState::exports`.
    pub fn new_proc(
        &mut self,
        name: Sym,
        lit: Arc<ast::ProcLit>,
        scope: ScopeId,
        span: Span,
    ) -> ProcId {
        let header = lit.header.clone();
        let is_poly = header
            .params
            .iter()
            .any(|p| p.baked || p.ty.as_ref().is_some_and(has_poly))
            || header
                .returns
                .iter()
                .any(|r| r.ty.as_ref().is_some_and(has_poly));
        let export = header
            .flags
            .program_export
            .as_ref()
            .map(|export| match export {
                Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                None => name.to_string(),
            });
        let id = self.pr.next_id(&lit);
        let is_macro = header.flags.expand();

        self.pr.add(
            id,
            ProcInfo {
                is_poly,
                poly_checked: is_poly,
                is_macro,
                code_insert_depth: self.code_insert_depth,
                export,
                ..ProcInfo::new(name, lit, scope, span)
            },
        );

        if self.pr.procs[id.0 as usize].export.is_some() {
            self.pr.exports.push(id);
        }

        id
    }

    /// A library has one procedure of a name, with one signature, so `p` declared `#foreign`
    /// cannot be polymorphic.
    pub(in crate::sema) fn check_foreign_not_poly(
        &self,
        p: ProcId,
        lit: &ast::ProcLit,
        span: Span,
    ) -> Result<()> {
        if lit.header.foreign.is_some() && self.proc(p).is_poly {
            return err_help(
                Code::ForeignPolymorphic,
                span,
                "a `#foreign` procedure cannot be polymorphic",
                "declare one with concrete types, and call it from a polymorphic procedure",
            );
        }

        Ok(())
    }

    /// `new_proc` for a procedure written in source. `x: $Name`, where `Name` already names
    /// something in `scope`, is the baked parameter `$x: Name`: `size: $int` fixes an array
    /// count and `code: $Code` takes code, as public code writes them. A name not declared
    /// there, or bound as a type variable of an enclosing polymorph, is a new type variable.
    pub fn new_source_proc(
        &mut self,
        name: Sym,
        lit: Arc<ast::ProcLit>,
        scope: ScopeId,
        span: Span,
    ) -> ProcId {
        let mut header = None;

        for (i, p) in lit.header.params.iter().enumerate() {
            let Some(ast::Expr {
                kind:
                    ast::ExprKind::PolyVar {
                        name: ty,
                        baked: false,
                    },
                span: ty_span,
                parens,
                id,
            }) = &p.ty
            else {
                continue;
            };

            if p.baked || p.auto_bake || p.variadic {
                continue;
            }

            // A type variable bound in an enclosing polymorph is a constant in that procedure's
            // scope, and the nested `$T` declares a new one.
            let declared = self.lookup(scope, *ty).is_ok_and(|ids| {
                !ids.is_empty()
                    && ids.iter().all(|&e| {
                        let entity = self.entity(e);

                        !(matches!(entity.kind, EntityKind::Const { .. })
                            && matches!(
                                self.scope(entity.scope).kind,
                                ScopeKind::Proc | ScopeKind::Block
                            ))
                    })
            });

            if !declared {
                continue;
            }

            let param = &mut header.get_or_insert_with(|| (*lit.header).clone()).params[i];

            param.baked = true;
            param.ty = Some(ast::Expr {
                kind: ast::ExprKind::Ident(*ty, crate::ast::AstId::fresh()),
                span: *ty_span,
                parens: *parens,
                id: *id,
            });
        }

        let lit = match header {
            Some(header) => Arc::new(lit.with_header(Arc::new(header))),
            None => lit,
        };

        let id = self.new_proc(name, lit, scope, span);

        self.note_nested_proc(id, scope);
        id
    }

    /// `(body: Code) -> body.type #expand`: a macro whose result type reads one of its `Code`
    /// parameters needs the argument to resolve that type, so the parameter is baked: each call
    /// with different code gets its own signature. Whether a parameter takes `Code` is decided
    /// from its resolved type; one that cannot be resolved yet is decided at a later use.
    fn bake_code_params_read_by_results(&mut self, id: ProcId) {
        let lit = self.proc(id).lit.clone();

        if !lit.header.flags.expand() {
            return;
        }

        let scope = self.proc(id).scope;

        for (i, p) in lit.header.params.iter().enumerate() {
            let (Some(name), Some(ty), false) = (p.name, &p.ty, p.baked) else {
                continue;
            };

            if !lit
                .header
                .returns
                .iter()
                .any(|r| r.ty.as_ref().is_some_and(|t| reads(t, name.name)))
            {
                continue;
            }

            // `$T/Code` takes what its restriction names.
            let written = match &ty.kind {
                ast::ExprKind::PolyRestricted {
                    restriction, ..
                } => restriction,
                _ => ty,
            };

            if has_poly(written) || self.eval_type(scope, written).ok() != Some(TypeId::CODE) {
                continue;
            }

            let proc = &mut self.pr.procs[id.0 as usize];
            let mut header = (*proc.lit.header).clone();

            header.params[i].baked = true;
            proc.lit = Arc::new(proc.lit.with_header(Arc::new(header)));
            proc.is_poly = true;
        }
    }

    /// A parameter typed with a bare polymorphic struct (`t: *Table`) makes the
    /// procedure polymorphic; that needs name resolution, so it is decided lazily.
    ///
    /// The answer is final only once every name it needed resolved: a name that cannot be
    /// resolved yet (a `#placeholder` a metaprogram has not defined) leaves the procedure
    /// unchecked, to be decided again, instead of fixing it as monomorphic.
    pub fn refresh_implicit_poly(&mut self, id: ProcId) -> Result<()> {
        self.bake_code_params_read_by_results(id);

        if self.proc(id).poly_checked {
            return Ok(());
        }

        // Set while resolving, so the names it resolves cannot start the same decision again.
        self.pr.procs[id.0 as usize].poly_checked = true;
        let header = self.proc(id).lit.header.clone();
        let scope = self.proc(id).scope;

        for p in &header.params {
            let Some(t) = &p.ty else {
                continue;
            };

            match self.mentions_poly_struct_resolved(scope, t) {
                Ok(true) => {
                    self.pr.procs[id.0 as usize].is_poly = true;
                    break;
                }
                Ok(false) => {}
                Err(_) => {
                    self.pr.procs[id.0 as usize].poly_checked = false;
                    return Ok(());
                }
            }
        }

        Ok(())
    }

    /// Does a type expression name a polymorphic struct without parameters?
    pub fn mentions_poly_struct(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<bool> {
        use ast::ExprKind as E;
        Ok(match &expr.kind {
            E::Ident(name, _) => self.ident_poly_struct(scope, *name)?.is_some(),
            E::Unary(_, e) => self.mentions_poly_struct(scope, e)?,
            E::ArrayType {
                elem, ..
            } => self.mentions_poly_struct(scope, elem)?,
            E::TypeDirective {
                ty, ..
            } => self.mentions_poly_struct(scope, ty)?,
            _ => false,
        })
    }

    /// `mentions_poly_struct`, but a name that exists and fails to resolve is an error rather
    /// than "no".
    fn mentions_poly_struct_resolved(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<bool> {
        use ast::ExprKind as E;
        Ok(match &expr.kind {
            E::Ident(name, _) => self.ident_poly_struct_resolved(scope, *name)?.is_some(),
            E::Unary(_, e) => self.mentions_poly_struct_resolved(scope, e)?,
            E::ArrayType {
                elem, ..
            } => self.mentions_poly_struct_resolved(scope, elem)?,
            E::TypeDirective {
                ty, ..
            } => self.mentions_poly_struct_resolved(scope, ty)?,
            _ => false,
        })
    }

    /// Returns the polymorphic struct that `name` denotes in `scope`, or `None` if it denotes something else or nothing, or if resolving it fails.
    pub fn ident_poly_struct(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Result<Option<value::PolyStructId>> {
        Ok(self.ident_poly_struct_resolved(scope, name).unwrap_or(None))
    }

    /// The polymorphic struct `name` denotes, `None` when it denotes something else or nothing,
    /// and an error when it names an entity that fails to resolve, or names nothing yet and a
    /// metaprogram can still add it.
    fn ident_poly_struct_resolved(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Result<Option<value::PolyStructId>> {
        let Ok(ids) = self.lookup(scope, name) else {
            return Ok(None);
        };

        // A metaprogram may still add the name, and it may be a polymorphic struct: not
        // knowing it yet is not an answer.
        if ids.is_empty() && self.epochs.code_may_arrive && !self.epochs.placeholders_final {
            return err(
                Code::UnknownIdentifier,
                Span::NONE,
                format!("unknown identifier `{name}`"),
            );
        }

        let [id] = ids[..] else {
            return Ok(None);
        };

        if matches!(self.entity(id).kind, EntityKind::Local { .. }) {
            return Ok(None);
        }

        Ok(match self.resolve_entity(id)? {
            Resolved::PolyStruct(ps) => Some(ps),
            _ => None,
        })
    }

    /// Returns the record of procedure `id`.
    pub fn proc(&self, id: ProcId) -> &ProcInfo {
        &self.pr.procs[id.0 as usize]
    }

    /// Whether `param` of `proc` is declared with the type `Code`: the type itself or a name
    /// for it, resolved where the procedure is defined. Only a bare name can denote it, so any
    /// other spelling (`*T`, `[] T`, `$T`) is answered without resolving.
    pub(crate) fn param_is_code(&mut self, proc: ProcId, param: &ast::Param) -> bool {
        self.param_code_known(proc, param).unwrap_or(false)
    }

    /// [`Self::param_is_code`], or `None` before the name has resolved to a type.
    pub(crate) fn param_code_known(&mut self, proc: ProcId, param: &ast::Param) -> Option<bool> {
        let Some(ty) = &param.ty else {
            // `$children := #code,null` takes the argument's code: it has the type of its default. A
            // parameter that is not baked is a value, and an overload that takes one beside it
            // (`add_build_string`'s `code := #code,null`) still matches the values it is given.
            return Some(
                param.baked
                    && matches!(
                        param.default.as_ref().map(|d| &d.kind),
                        Some(ast::ExprKind::Code(..))
                    ),
            );
        };
        let ast::ExprKind::Ident(name, _) = ty.kind else {
            return Some(false);
        };
        // Every call asks this of each parameter of each candidate, and a name that resolved to
        // a type keeps meaning it.
        let key = (proc, ty.span, name);
        // The facts of the answer are kept while a body that asked is there.
        let first = self.ed.probed(proc, ty.span);

        if !first && let Some(&is_code) = self.caches.param_is_code.get(&key) {
            return Some(is_code);
        }

        let scope = self.proc(proc).scope;
        // What the name resolves to is kept apart from the body that asked first, so that
        // another body asking finds it, and from the signature's own: no body asking leaves none.
        let frame = self.ide_enter(Owner::Probe(proc));
        let resolved = match self.named_type(scope, name) {
            Some(named) => named,
            None => self.eval_type(scope, ty),
        };

        self.ide_leave(frame);

        match resolved {
            Ok(ty) => {
                let is_code = ty == TypeId::CODE;

                self.caches.param_is_code.insert(key, is_code);
                Some(is_code)
            }
            // `b: T` beside `a: $T` never resolves here: it stands for whatever a call binds, and
            // an answer of "not yet" would have each large overload set summarized again.
            Err(_) if self.header_introduces(proc, name) => {
                self.caches.param_is_code.insert(key, false);
                Some(false)
            }
            Err(_) => None,
        }
    }

    /// Whether a parameter of `proc` introduces the polymorphic variable `name` with `$name`.
    fn header_introduces(&self, proc: ProcId, name: Sym) -> bool {
        let lit = self.proc(proc).lit.clone();
        let mut found = false;
        let mut stack = Vec::new();

        for ty in lit.header.params.iter().filter_map(|p| p.ty.as_ref()) {
            ast::walk::walk_node(ast::walk::Node::Expr(ty), &mut stack, &mut |node, _| {
                found |= matches!(node, ast::walk::Node::Expr(e) if matches!(
                    e.kind,
                    ast::ExprKind::PolyVar { name: n, .. }
                    | ast::ExprKind::PolyRestricted { name: n, .. } if n == name
                ));
                !found
            });
        }

        found
    }

    /// The type `name` stands for in `scope` when it is declared as exactly one type, found
    /// without evaluating an expression. `None` for anything else (an overload set, a local, a
    /// name that is declared another way): the caller evaluates it.
    fn named_type(&mut self, scope: ScopeId, name: Sym) -> Option<Result<TypeId>> {
        if self.ed.is_live() {
            return None;
        }

        let ids = self.lookup(scope, name).ok()?;
        let [id] = ids[..] else {
            return None;
        };

        if matches!(self.entity(id).kind, EntityKind::Local { .. }) {
            return None;
        }

        match self.resolve_entity(id) {
            Ok(Resolved::Const {
                value: Value::Type(ty),
                ..
            }) => Some(Ok(ty)),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        }
    }

    /// Returns the signature of a non-polymorphic procedure or instance, resolving it on first use.
    ///
    /// Fails with `ProcSignatureDependsItself` if resolving it needs its own signature.
    pub fn signature(&mut self, id: ProcId, span: Span) -> Result<Arc<Signature>> {
        if let Some(sig) = &self.proc(id).sig {
            return Ok(sig.clone());
        }

        let frame = self.ide_enter(Owner::Signature(id));
        // A parameter naming a polymorphic struct bare (`f: *Table`) makes it polymorphic,
        // which must be known before its types are: `*Table` alone is a type too.
        let implicit = self.refresh_implicit_poly(id);

        if implicit.is_ok() && self.proc(id).is_poly {
            self.ide_leave(frame);

            // The asker's error, not the procedure's: replacing the asker must take it back.
            return Err(Box::new(self.no_one_signature(id, span)));
        }

        let sig = implicit.and_then(|()| self.make_signature(id, span));

        if let Err(error) = &sig {
            self.ed.failed(Owner::Signature(id), error);
        }

        self.ide_leave(frame);
        sig
    }

    /// The error of asking the polymorphic `id` for its signature, at `span`.
    fn no_one_signature(&self, id: ProcId, span: Span) -> Diagnostic {
        Diagnostic::new(
            Code::ProcPolymorphicProcedure,
            span,
            format!(
                "polymorphic procedure `{}` needs arguments to determine its types",
                self.proc(id).name
            ),
        )
        .with_help("call it with arguments, or name the types it takes: `f(int)`")
    }

    /// The part of `signature` that runs once: the procedure has no signature yet.
    fn make_signature(&mut self, id: ProcId, span: Span) -> Result<Arc<Signature>> {
        if self.proc(id).sig_resolving {
            self.epochs.in_progress_misses += 1;

            return Err(Box::new(
                Diagnostic::new(
                    Code::ProcSignatureDependsItself,
                    self.proc(id).span,
                    format!("signature of `{}` depends on itself", self.proc(id).name),
                )
                .with_help("a parameter or result type cannot be computed from the procedure being declared"),
            ));
        }

        let mut seen: Vec<(Sym, Span)> = Vec::new();

        for param in &self.proc(id).lit.header.params {
            if let Some(name) = param.name
                && name.name.as_str() != "_"
            {
                if let Some(&(_, first)) = seen.iter().find(|(n, _)| *n == name.name) {
                    return Err(Box::new(
                        Diagnostic::new(
                            Code::AlreadyDeclaredScope,
                            name.span,
                            format!("`{}` is already declared in this scope", name.name),
                        )
                        .with_label("declared again here")
                        .with_note(first, format!("`{}` is first declared here", name.name)),
                    ));
                }

                seen.push((name.name, name.span));
            }
        }

        self.pr.procs[id.0 as usize].sig_resolving = true;
        let result = self.build_signature(id);

        self.pr.procs[id.0 as usize].sig_resolving = false;
        let sig = Arc::new(result?);

        if self.proc(id).bindings.is_some() {
            self.check_instance_defaults(id, &sig, span)?;
        }

        self.check_macro_declaration(id)?;
        self.check_operator_declaration(id, &sig)?;
        self.pr.procs[id.0 as usize].sig = Some(sig.clone());
        Ok(sig)
    }

    /// Rejects a `#foreign` macro: it is expanded at the call, so it has no symbol to link.
    pub(in crate::sema) fn check_macro_declaration(&self, id: ProcId) -> Result<()> {
        let p = self.proc(id);

        if p.is_macro && p.lit.header.foreign.is_some() {
            return err(
                Code::ProcMacroForeign,
                p.span,
                format!(
                    "macro `{}` cannot be `#foreign`: it is expanded at the call, so it has no symbol to link",
                    p.name
                ),
            );
        }

        Ok(())
    }

    /// Rejects the `operator` declarations the language has no use for: the assignment `=` and
    /// the member dot are not overloadable, `operator !` turns its operand into a `bool`, and an
    /// operator on built-in types alone always means the built-in one.
    fn check_operator_declaration(&mut self, id: ProcId, sig: &Signature) -> Result<()> {
        let name = self.proc(id).name;
        let span = self.proc(id).span;
        let symbol = match name.as_str().strip_prefix("operator") {
            // `operator_text` is an ordinary name.
            Some(symbol) if symbol.starts_with(|c: char| c.is_ascii_punctuation() && c != '_') => {
                symbol
            }
            _ => return Ok(()),
        };

        if matches!(symbol, "=" | ".") {
            return err(
                Code::OperatorNotOverloadable,
                span,
                format!("the operator `{symbol}` cannot be overloaded"),
            );
        }

        if symbol == "!" && sig.returns.as_slice() != [TypeId::BOOL] {
            return err(Code::OperatorNotBool, span, "operator ! must return bool");
        }

        if !sig.params.iter().any(|p| self.ty.overloadable(p.ty)) {
            let types: Vec<String> = sig
                .params
                .iter()
                .map(|p| format!("`{}`", self.ty.types.name(p.ty)))
                .collect();

            return crate::sema::err_help(
                Code::OperatorBuiltInOperands,
                span,
                format!(
                    "`operator {symbol}` on {} is never called: an operator on built-in types cannot be replaced",
                    types.join(" and ")
                ),
                "give one operand a type of your own, such as a struct, or write a procedure with a name",
            );
        }

        Ok(())
    }

    /// Checks each default of the instance `id` of a polymorphic procedure against its
    /// parameter's type, as a call that takes the default would. A default can depend on the
    /// bindings (`y: T = 5`), so it has to fit every instance, not only those whose calls use it.
    /// It runs once, when the instance's signature is made; the error stands at the default, with
    /// a note at the call (`span`) that instantiated the procedure.
    fn check_instance_defaults(&mut self, id: ProcId, sig: &Signature, span: Span) -> Result<()> {
        let header = self.proc(id).lit.header.clone();
        let runtime = header.params.iter().filter(|p| !p.baked);

        for (declared, param) in runtime.zip(&sig.params) {
            let Some(default) = &param.default else {
                continue;
            };

            if declared.ty.is_none()
                || param.variadic
                || matches!(
                    default.kind,
                    ast::ExprKind::CallerCode
                        | ast::ExprKind::CallerLocation
                        | ast::ExprKind::ScopeValue(ast::ScopeValue::Caller)
                )
            {
                continue;
            }

            let mut scratch = self.scratch_ctx(sig.scope);
            let checked = self
                .check_expr(&mut scratch, sig.scope, default, Some(param.ty))
                .and_then(|op| self.convert(&mut scratch, op, param.ty, default));

            if let Err(mut error) = checked {
                if span != Span::NONE {
                    let note = self.instantiation_note(id, sig.scope, &header);

                    error.notes.push((span, note));
                }

                return Err(error);
            }
        }

        Ok(())
    }

    /// `` `f` is instantiated here with `T = string` ``: the types the polymorphic variables of
    /// the instance `id` were bound to in `scope`.
    pub(super) fn instantiation_note(
        &self,
        id: ProcId,
        scope: ScopeId,
        header: &ast::ProcHeader,
    ) -> String {
        let mut bound = Vec::new();

        for name in super::super::calls::header_poly_names(header) {
            let ty = self.scope_names(scope, name).and_then(|ids| {
                match &self.entity(*ids.first()?).kind {
                    EntityKind::Const {
                        value: Value::Type(ty),
                        ..
                    } => Some(*ty),
                    _ => None,
                }
            });

            if let Some(ty) = ty {
                let text = format!("`{name} = {}`", self.ty.types.name(ty));

                if !bound.contains(&text) {
                    bound.push(text);
                }
            }
        }

        let name = self.proc(id).name;

        if bound.is_empty() {
            format!("`{name}` is instantiated here")
        } else {
            format!("`{name}` is instantiated here with {}", bound.join(", "))
        }
    }

    /// A parameter or result type naming parameters: checked with the parameters in scope
    /// (only their types are known).
    fn type_from_params(
        &mut self,
        scope: ScopeId,
        t: &ast::Expr,
        params: &[ParamInfo],
    ) -> Result<TypeId> {
        let inner = self.new_hidden_scope(scope);
        let mut scratch = self.scratch_ctx(inner);
        let depth = self.scope(inner).proc_depth;

        for param in params {
            let Some(name) = param.name else {
                continue;
            };
            let addr = scratch.b.iconst(ir::Ty::Ptr, 0);

            self.add_entity(
                inner,
                name,
                param.span,
                EntityKind::Local {
                    ty: param.ty,
                    addr,
                    depth,
                },
                false,
            );
        }

        let op = self.check_expr(&mut scratch, inner, t, Some(TypeId::TYPE))?;
        self.operand_as_type(op, t.span)
    }

    fn build_signature(&mut self, id: ProcId) -> Result<Signature> {
        self.check_proc_modify(id)?;
        let p = self.proc(id);
        let header = p.lit.header.clone();

        validate_variadic_header(&header)?;
        let scope = p.bindings.unwrap_or(p.scope);
        // Baked (`$x`) parameters are constants of the instance, not runtime parameters.
        let runtime: Vec<&ast::Param> = header.params.iter().filter(|p| !p.baked).collect();
        // A type may name a later parameter (`info: *r.Info, r: *$R`, n00bmind/reflector):
        // such types are resolved after the others.
        let names_later = |c: &Compiler, i: usize| {
            runtime[i].ty.as_ref().is_some_and(|t| {
                (t.span.file.0 as usize) < c.src.sources.len() && {
                    let text = c.src.sources.snippet(t.span);
                    let word = |ch: char| ch.is_alphanumeric() || ch == '_';

                    text.split(|ch: char| !word(ch)).any(|w| {
                        runtime[i + 1..]
                            .iter()
                            .any(|p| p.name.is_some_and(|n| n.name.as_str() == w))
                    })
                }
            })
        };
        let deferred: Vec<bool> = (0..runtime.len()).map(|i| names_later(self, i)).collect();
        let mut slots: Vec<Option<ParamInfo>> = vec![None; runtime.len()];

        for pass in [false, true] {
            for (i, param) in runtime.iter().enumerate() {
                if deferred[i] != pass {
                    continue;
                }

                let params: Vec<ParamInfo> = slots.iter().flatten().cloned().collect();

                slots[i] = Some(self.param_info(scope, &header, param, &params)?);
            }
        }

        let params: Vec<ParamInfo> = slots.into_iter().flatten().collect();
        self.finish_signature(id, scope, &header, params)
    }

    /// The type of a parameter whose default is `#caller_code`, `#scope_caller` or
    /// `#caller_location`: what the caller supplies has a fixed type, so the parameter needs none.
    pub(in crate::sema) fn caller_default_type(
        &mut self,
        default: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        Ok(Some(match &default.kind {
            ast::ExprKind::CallerCode => TypeId::CODE,
            ast::ExprKind::ScopeValue(ast::ScopeValue::Caller) => TypeId::SCOPE,
            ast::ExprKind::CallerLocation => {
                self.preload_type(PreludeType::SourceCodeLocation, default.span)?
            }
            _ => return Ok(None),
        }))
    }

    fn param_info(
        &mut self,
        scope: ScopeId,
        header: &ast::ProcHeader,
        param: &ast::Param,
        params: &[ParamInfo],
    ) -> Result<ParamInfo> {
        {
            let own = self.own_struct_instance(scope, param);
            let ty = match (&param.ty, &param.default) {
                _ if let Some(ty) = own => ty,
                (Some(t), _) if self.src.mentions_param(t, params) => {
                    self.type_from_params(scope, t, params)?
                }
                (Some(t), _) => self.eval_type(scope, t)?,
                (None, Some(d)) if let Some(ty) = self.caller_default_type(d)? => ty,
                (None, Some(d)) if let Some(ty) = self.base_context_member_type(d)? => ty,
                (None, Some(d)) => {
                    // Only the type matters; defaults like `context.allocator` are runtime values.
                    let op = self.check_expr_no_emit(scope, d)?;

                    match op {
                        Operand::Const {
                            ty,
                            value,
                            untyped: true,
                            ..
                        } => self.ty.declared_untyped(ty, &value),
                        Operand::Procs(p) if p.len() == 1 => self.proc_type(p[0], param.span)?,
                        Operand::Type(_) => TypeId::TYPE,
                        other => other.ty(),
                    }
                }
                (None, None) => {
                    return err(Code::InternalError, param.span, "parameter needs a type");
                }
            };
            // `user := null` declares a `*void`, as `p := null;` does.
            let ty = if ty == TypeId::NULL {
                self.ty.types.pointer(TypeId::VOID)
            } else {
                ty
            };
            let ty = if param.variadic && !header.uses_c_abi() {
                self.ty.types.array(ty, ArrayKind::View)
            } else {
                ty
            };

            Ok(ParamInfo {
                name: param.name.map(|n| n.name),
                ty,
                default: param.default.clone(),
                callable: if matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) {
                    self.callable_expression_parameters(
                        scope,
                        param.ty.as_ref().or(param.default.as_ref()),
                    )?
                } else {
                    None
                },
                variadic: param.variadic,
                using: param.using,
                using_filter: param.using_filter.clone(),
                discard: param.discard,
                span: param.span,
            })
        }
    }

    /// The instance of a bare polymorphic struct a parameter was given when another parameter
    /// bound the same name to a different one (`(a: Table, b: Table)`).
    fn own_struct_instance(&mut self, scope: ScopeId, param: &ast::Param) -> Option<TypeId> {
        let key = super::super::calls::own_instance_key(param.name?.name);
        let id = *self.scope_names(scope, key)?.first()?;
        let Resolved::Const {
            value: Value::Type(mut ty),
            ..
        } = self.resolve_entity(id).ok()?
        else {
            return None;
        };
        let mut shape = param.ty.as_ref()?;

        while let ast::ExprKind::Unary(ast::UnOp::Star, inner) = &shape.kind {
            ty = self.ty.types.pointer(ty);
            shape = inner;
        }

        Some(ty)
    }

    fn finish_signature(
        &mut self,
        id: ProcId,
        scope: ScopeId,
        header: &ast::ProcHeader,
        params: Vec<ParamInfo>,
    ) -> Result<Signature> {
        let mut returns = Vec::new();
        let mut return_callables = Vec::new();
        let mut return_names = Vec::new();

        for r in &header.returns {
            let ty = match (&r.ty, &r.default) {
                (Some(t), _) if self.src.mentions_param(t, &params) => {
                    self.type_from_params(scope, t, &params)?
                }
                (Some(t), _) => self.eval_type(scope, t)?,
                (None, Some(d)) => match self.eval_const(scope, d, None)? {
                    Operand::Const {
                        ty,
                        value,
                        untyped: true,
                        ..
                    } => self.ty.declared_untyped(ty, &value),
                    other => other.ty(),
                },
                (None, None) => {
                    return err(Code::InternalError, r.span, "result needs a type");
                }
            };

            if let Some(n) = r.name
                && self.ed.is_live()
            {
                self.ide_note_param_name(n.span, n.name, ty);
            }

            // A lone `void` result means no result; next to others it is a value of its own.
            if ty != TypeId::VOID || header.returns.len() > 1 {
                returns.push(ty);
                return_callables.push(if matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) {
                    self.callable_expression_parameters(
                        scope,
                        r.ty.as_ref().or(r.default.as_ref()),
                    )?
                } else {
                    None
                });
                return_names.push(r.name.map(|n| n.name));
            }
        }

        if let Some(ty) = self.lambda_return_type(id, scope, &params)?
            && ty != TypeId::VOID
        {
            returns.push(ty);
            return_callables.push(None);
            return_names.push(None);
        }

        if !self.proc(id).is_macro {
            for param in &params {
                if param.ty == TypeId::SCOPE {
                    return err(
                        Code::ScopeParameterNotMacro,
                        param.span,
                        format!(
                            "a `Scope` parameter is only allowed on a macro: mark `{}` `#expand`",
                            self.proc(id).name
                        ),
                    );
                }

                self.ensure_storage_type(param.ty, param.span)?;
            }
        }

        for &ty in &returns {
            self.ensure_storage_type(ty, self.proc(id).span)?;
        }

        let c_call = header.uses_c_abi();
        let c_varargs = c_call && params.last().is_some_and(|p| p.variadic);
        let has_context = !c_call && !header.flags.no_context() && !header.flags.intrinsic();
        let proc_type = ProcType {
            params: params
                .iter()
                .filter(|p| !(c_varargs && p.variadic))
                .map(|p| p.ty)
                .collect(),
            returns: returns.clone(),
            variadic: params
                .iter()
                .position(|p| p.variadic)
                .filter(|_| !c_varargs),
            c_varargs,
            c_call,
            no_context: !has_context,
            non_pod_return: header.flags.cpp_return_type_is_non_pod(),
            cpp_method: header.flags.cpp_method(),
        };
        let ty = self.ty.types.intern(TypeKind::Proc(Arc::new(proc_type)));

        Ok(Signature {
            params,
            returns,
            return_callables,
            return_names,
            ty,
            has_context,
            c_call,
            c_varargs,
            scope,
        })
    }

    /// Returns the procedure type of `id`, resolving its signature if needed.
    pub fn proc_type(&mut self, id: ProcId, span: Span) -> Result<TypeId> {
        Ok(self.signature(id, span)?.ty)
    }

    /// Two procedures declared in one scope under one name must differ in their parameter types
    /// (polymorphic ones are told apart when a call picks between them). Checked when the
    /// overload set is first used.
    pub fn check_identical_overloads(&mut self, ids: &[EntityId]) -> Result<()> {
        if self.ns.overload_sets_checked.contains(ids) {
            return Ok(());
        }

        // The procedures met, and the first declaration of each scope, parameter types and
        // variadic-ness.
        let mut procs: crate::fxhash::HashSet<ProcId> = crate::fxhash::HashSet::default();
        let mut shapes: crate::fxhash::HashMap<(ScopeId, Arc<[TypeId]>, bool), EntityId> =
            crate::fxhash::HashMap::default();
        // A member that cannot be resolved yet (a `#placeholder` in its parameters) reports
        // its own error; the set is checked again once it can be compared.
        let mut complete = true;

        for &id in ids {
            let Ok(
                Resolved::Proc(proc)
                | Resolved::Const {
                    value: Value::Proc(proc),
                    ..
                },
            ) = self.resolve_entity(id)
            else {
                complete = false;
                continue;
            };

            if self.proc(proc).is_poly || !self.proc(proc).lit.has_body() {
                continue;
            }

            let span = self.entity(id).span;
            let Ok(sig) = self.signature(proc, span) else {
                complete = false;
                continue;
            };
            let TypeKind::Proc(ty) = self.ty.types.kind(sig.ty).clone() else {
                continue;
            };

            // Two aliases of one procedure are the same overload, not a clash.
            if !procs.insert(proc) {
                continue;
            }

            let scope = self.binding_scope(self.entity(id).scope);
            let params: Arc<[TypeId]> = ty.params.iter().copied().collect();
            // The type marks only a trailing `..` parameter; one followed by defaulted
            // parameters still separates the procedure from an array overload.
            let variadic = sig.params.iter().any(|p| p.variadic);

            if let Some(&first) = shapes.get(&(scope, params.clone(), variadic)) {
                let name = self.entity(id).name;
                let first = self.entity(first).span;

                if let Some(facts) = self.ed.facts_mut() {
                    facts.clashing.insert(name);
                }

                return Err(Box::new(
                    Diagnostic::new(
                        Code::ProcTwoProceduresName,
                        span,
                        "two procedures with this name have identical parameter types",
                    )
                    .with_label("this declaration cannot be told apart from the first")
                    .with_note(first, "the first declaration")
                    .with_help("change a parameter's type, or remove one of them"),
                ));
            }

            shapes.insert((scope, params, variadic), id);
        }

        // Only a clean, fully compared set is remembered: a caller that swallows the error (a
        // speculative lookup) must not hide it from the next check.
        if complete {
            self.ns.overload_sets_checked.insert(ids.to_vec());
        }

        Ok(())
    }
}

impl SourceState {
    /// Does type `t` name one of the parameters (`-> type_of(asset)`, `p: cache.Proc`)?
    fn mentions_param(&self, t: &ast::Expr, params: &[ParamInfo]) -> bool {
        if (t.span.file.0 as usize) >= self.sources.len() {
            return false;
        }

        let text = self.sources.snippet(t.span);
        let word = |c: char| c.is_alphanumeric() || c == '_';

        text.split(|c: char| !word(c)).any(|w| {
            params
                .iter()
                .any(|p| p.name.is_some_and(|n| n.as_str() == w))
        })
    }
}

/// Whether the expression `expr` reads the name `name`.
fn reads(expr: &ast::Expr, name: Sym) -> bool {
    let mut found = false;

    walk_node(Node::Expr(expr), &mut Vec::new(), &mut |node, _| {
        if let Node::Expr(e) = node {
            found |= matches!(e.kind, ast::ExprKind::Ident(n, _) if n == name);
        }

        !found
    });
    found
}
