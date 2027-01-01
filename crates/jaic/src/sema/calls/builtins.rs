//! Built-in procedures (`size_of`, `type_of`, `is_constant`, ...) and procedure-type helpers.

use super::{
    Arc, ArrayKind, BuiltinProc, CallArg, Compiler, Diagnostic, E, FnCtx, Operand, OwnType,
    PreludeType, ProcId, Result, ScopeId, ScopeKind, Span, Ty, TypeId, TypeKind, Value, ast, err,
    ir, procs,
};
use crate::diagnostics::Code;
use crate::intern::Sym;
use crate::sema::code_export::Expression;
use crate::sema::err_help;
use crate::sema::lower::Origin;
use crate::sema::scope;
use crate::sema::typed::TypedCall;

impl Compiler {
    pub(super) fn check_builtin(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        b: BuiltinProc,
        args: &[ast::Arg],
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let _ = expected;
        let Some(arg) = args.first() else {
            let name = b.name();

            return Err(Box::new(
                Diagnostic::new(
                    Code::CallBuiltinNeedsArgument,
                    span,
                    format!("`{name}` needs an argument"),
                )
                .with_help(format!(
                    "pass the type or expression to inspect: `{name}(x)`"
                )),
            ));
        };

        // `offset_of(T, "member")` takes two; every other one a single argument, by position.
        let takes = if b == BuiltinProc::OffsetOf {
            2
        } else {
            1
        };

        if let Some(extra) = args
            .iter()
            .enumerate()
            .find_map(|(i, a)| (i >= takes || a.name.is_some()).then_some(a))
        {
            let name = b.name();

            return err(
                Code::ArgumentCount,
                extra.value.span,
                format!(
                    "`{name}` takes {} by position",
                    if takes == 1 {
                        "one argument"
                    } else {
                        "two arguments"
                    }
                ),
            );
        }

        match b {
            BuiltinProc::SizeOf | BuiltinProc::AlignOf => {
                self.builtin_size_or_align(f, b, scope, arg, span)
            }
            BuiltinProc::CodeOf => self.builtin_code_of(scope, arg),
            BuiltinProc::TypeOf => self.builtin_type_of(scope, arg, span),
            BuiltinProc::TypeInfo => self.builtin_type_info(f, scope, arg, span),
            BuiltinProc::IsConstant => self.builtin_is_constant(scope, arg),
            BuiltinProc::InitializerOf => self.builtin_initializer_of(f, scope, arg, span),
            BuiltinProc::OffsetOf => self.builtin_offset_of(f, scope, arg, args, span),
            BuiltinProc::IsValueType => self.builtin_is_value_type(f, scope, arg, span),
        }
    }

    /// `size_of(T)` and `align_of(T)`: a constant of the type, or an error for a `Type` variable.
    fn builtin_size_or_align(
        &mut self,
        f: &FnCtx,
        b: BuiltinProc,
        scope: ScopeId,
        arg: &ast::Arg,
        span: Span,
    ) -> Result<Operand> {
        let name = if b == BuiltinProc::SizeOf {
            "size_of"
        } else {
            "align_of"
        };

        if let E::Member(base, field) = &arg.value.kind
            && self.type_field_type(scope, &arg.value)?.is_some()
            && let Ok(Operand::Type(t)) = self.check_member_base(scope, base)
        {
            return Err(Box::new(self.member_without_instance(
                t,
                field.name,
                arg.value.span,
            )));
        }

        let op = self.check_expr_no_emit(scope, &arg.value)?;

        // The argument was checked apart from the body, so its type is noted here.
        self.record_expression_type(f, arg.value.span, op.ty(), false);

        let ty = match op {
            Operand::Type(t) => t,
            Operand::Const {
                value: Value::Type(t),
                ..
            } => t,
            Operand::Value {
                ty: TypeId::TYPE, ..
            }
            | Operand::Place {
                ty: TypeId::TYPE, ..
            } => {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::CallNeedsConstantType,
                        arg.value.span,
                        format!("`{name}` needs a constant type, but this is a `Type` variable"),
                    )
                    .with_label("not a compile-time constant")
                    .with_help(
                        "a variable's value is only known at run time; use \
                         `(cast(*Type_Info) t).runtime_size` (see `type_info(...)`) \
                         to read a type's size from a variable",
                    ),
                ));
            }
            // A polymorphic struct whose parameters all have defaults names that instance.
            Operand::PolyStruct(ps) if self.ty.poly_struct_has_defaults(ps) => {
                self.instantiate_struct(ps, Vec::new(), arg.value.span)?
            }
            Operand::PolyStruct(_) => {
                return err(
                    Code::ExpectedType,
                    arg.value.span,
                    "expected a type, found a polymorphic struct: it has no size until every parameter is given",
                );
            }
            Operand::Value {
                ..
            }
            | Operand::Place {
                ..
            } => {
                return crate::sema::err_help(
                    Code::SizeOfVariable,
                    arg.value.span,
                    format!("`{name}` takes a type, and this is a value"),
                    format!("write `{name}(type_of(...))` around it"),
                );
            }
            other => other.ty(),
        };

        let v = if b == BuiltinProc::SizeOf {
            self.size_of(ty, span)?
        } else {
            self.align_of(ty, span)?
        };

        if self
            .ty
            .types
            .layout_varies(ty, b == BuiltinProc::SizeOf, b == BuiltinProc::AlignOf)
        {
            self.epochs.target_reads += 1;
        }

        Ok(Operand::Const {
            ty: TypeId::S64,
            value: Value::Int(v as i128),
            untyped: true,
            origin: Origin::Computed,
        })
    }

    /// Whether `cond` is `size_of(T) == N`, `align_of(T) == N`, `offset_of(T, "member") == N` or
    /// `offset_of(T.member) == N` with `T` the name of a type and `N` an integer literal, and
    /// if so whether it holds. Bindings write thousands of these, and the general check builds
    /// a function context, a scope and an operand for each. `None` means the condition is
    /// anything else, or the editor is attached; the caller then checks it as an expression,
    /// which also gives the errors this does not.
    pub(in crate::sema) fn constant_layout_condition(
        &mut self,
        scope: ScopeId,
        cond: &ast::Expr,
    ) -> Result<Option<bool>> {
        let E::Binary(ast::BinOp::Eq, lhs, rhs) = &cond.kind else {
            return Ok(None);
        };
        let (
            E::Call {
                callee,
                args,
                ..
            },
            E::Int(wanted, _),
        ) = (&lhs.kind, &rhs.kind)
        else {
            return Ok(None);
        };
        let (E::Ident(name), Some(wanted)) = (&callee.kind, i64::try_from(wanted.get()).ok())
        else {
            return Ok(None);
        };

        if self.ed.is_live()
            || args.is_empty()
            || args.len() > 2
            || args
                .iter()
                .any(|a| a.name.is_some() || a.target.is_some() || a.context || a.spread)
        {
            return Ok(None);
        }

        let Some(b) = self.builtin_proc_named(scope, *name)? else {
            return Ok(None);
        };
        let span = lhs.span;
        // Typed code export reads what checking the condition records of each part of it.
        let at = Expression::constant_in(scope);
        let found = match (b, &args[..]) {
            (BuiltinProc::SizeOf | BuiltinProc::AlignOf, [arg]) => {
                let E::Ident(ty_name) = &arg.value.kind else {
                    return Ok(None);
                };
                let Some(ty) = self.plain_type_named(scope, *ty_name, arg.value.span)? else {
                    return Ok(None);
                };

                self.record_expression_type_in(at, arg.value.span, TypeId::TYPE, false);

                if b == BuiltinProc::SizeOf {
                    self.size_of(ty, span)?
                } else {
                    self.align_of(ty, span)?
                }
            }
            (BuiltinProc::OffsetOf, [arg]) => {
                let E::Member(base, field) = &arg.value.kind else {
                    return Ok(None);
                };
                let E::Ident(ty_name) = &base.kind else {
                    return Ok(None);
                };
                let Some(ty) = self.plain_type_named(scope, *ty_name, base.span)? else {
                    return Ok(None);
                };

                self.record_expression_type_in(at, base.span, TypeId::TYPE, false);

                let Some((offset, _)) = self.member_offset(ty, field.name.as_str(), span)? else {
                    return Ok(None);
                };

                offset
            }
            (BuiltinProc::OffsetOf, [arg, member]) => {
                let (E::Ident(ty_name), E::Str(path)) = (&arg.value.kind, &member.value.kind)
                else {
                    return Ok(None);
                };
                let Some(mut ty) = self.plain_type_named(scope, *ty_name, arg.value.span)? else {
                    return Ok(None);
                };

                self.record_expression_type_in(at, arg.value.span, TypeId::TYPE, false);

                let path = String::from_utf8_lossy(path);
                let mut offset = 0;

                for part in path.split('.') {
                    let Some((o, t)) = self.member_offset(ty, part, span)? else {
                        return Ok(None);
                    };

                    offset += o;
                    ty = t;
                }

                offset
            }
            _ => return Ok(None),
        };

        self.record_expression_type_in(at, lhs.span, TypeId::S64, false);
        self.record_expression_type_in(at, rhs.span, TypeId::S64, false);
        self.record_expression_type_in(at, lhs.span, TypeId::S64, true);
        self.record_expression_type_in(at, rhs.span, TypeId::S64, true);
        self.record_expression_type_in(at, cond.span, TypeId::BOOL, false);

        Ok(Some(i128::from(found) == i128::from(wanted)))
    }

    /// The builtin procedure `name` means from `scope`, when nothing hides it.
    fn builtin_proc_named(&mut self, scope: ScopeId, name: Sym) -> Result<Option<BuiltinProc>> {
        let scope::Found::Entities(ids) = self.lookup_full(scope, name)? else {
            return Ok(None);
        };

        Ok(match ids[..] {
            [id] => match self.entity(id).kind {
                scope::EntityKind::Builtin(scope::Builtin::Proc(p)) => Some(p),
                _ => None,
            },
            _ => None,
        })
    }

    /// `code_of(x)`: the code of a procedure (its header and body), else of the expression.
    fn builtin_code_of(&mut self, scope: ScopeId, arg: &ast::Arg) -> Result<Operand> {
        // The code of a procedure (its header and body), else of the expression.
        let proc = match self.check_expr_no_emit(scope, &arg.value) {
            Ok(Operand::Procs(p)) if p.len() == 1 => Some(p[0]),
            Ok(Operand::Const {
                value: Value::Proc(p),
                ..
            }) => Some(p),
            _ => None,
        };
        let id = match proc {
            Some(p) => {
                let (lit, span, pscope) = (
                    self.proc(p).lit.clone(),
                    self.proc(p).span,
                    self.proc(p).scope,
                );
                let expr = ast::Expr {
                    kind: ast::ExprKind::Proc(lit),
                    span,
                    parens: None,
                    id: crate::ast::AstId::fresh(),
                };
                let id = self.add_code(Arc::new(ast::CodeBody::Expr(expr)), pscope);

                self.pr.code_procs.insert(id.0 as usize, p);
                id
            }
            None => self.add_code(Arc::new(ast::CodeBody::Expr(arg.value.clone())), scope),
        };

        Ok(Operand::Const {
            ty: TypeId::CODE,
            value: Value::Code(id),
            untyped: false,
            origin: Origin::Computed,
        })
    }

    /// `type_of(x)`: the type of an expression without evaluating it.
    fn builtin_type_of(&mut self, scope: ScopeId, arg: &ast::Arg, span: Span) -> Result<Operand> {
        if let Some(t) = self.type_field_type(scope, &arg.value)? {
            return Ok(Operand::Type(t));
        }

        // Only the type is needed, so an enclosing procedure's local is fine
        // (`#run f(type_of(local))` inside a body).
        if let Some(t) = self.outer_local_type(scope, &arg.value)? {
            return Ok(Operand::Type(t));
        }

        let op = match self.check_expr_no_emit(scope, &arg.value) {
            Ok(op) => op,
            Err(e) => match self.enclosing_struct_field_type(scope, &arg.value)? {
                Some(t) => return Ok(Operand::Type(t)),
                None => return Err(e),
            },
        };
        let ty = match op {
            Operand::Type(_) | Operand::PolyStruct(_) => TypeId::TYPE,
            Operand::Const {
                ty,
                value,
                untyped: true,
                ..
            } => self.ty.default_untyped(ty, &value),
            Operand::Procs(p) if p.len() == 1 && self.proc(p[0]).is_poly => {
                self.poly_proc_type(p[0])
            }
            Operand::Procs(p) if p.len() == 1 => self.proc_type(p[0], span)?,
            other => other.ty(),
        };

        Ok(Operand::Type(self.ty.written_type(ty)))
    }

    /// `type_info(T)`: a pointer to the type's descriptor.
    fn builtin_type_info(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        arg: &ast::Arg,
        span: Span,
    ) -> Result<Operand> {
        let op = self.check_expr(f, scope, &arg.value, Some(TypeId::TYPE))?;

        if matches!(
            op,
            Operand::Value {
                ty: TypeId::TYPE,
                ..
            } | Operand::Place {
                ty: TypeId::TYPE,
                ..
            }
        ) {
            // A runtime `Type` is already a `*Type_Info`.
            let (_, v) = self.rvalue(f, op, span)?;
            let info = self.preload_type(PreludeType::TypeInfo, span)?;

            return Ok(Operand::Value {
                ty: self.ty.types.pointer(info),
                val: v,
            });
        }

        // A generic struct named without arguments has the descriptor its instances
        // carry as `polymorph_source_struct`.
        if let Operand::PolyStruct(ps) = op
            && !self.ty.poly_structs[ps.0 as usize]
                .lit
                .params
                .iter()
                .all(|p| p.default.is_some())
        {
            let desc = self.preload_type(PreludeType::TypeInfoStruct, span)?;
            let (key, name) = {
                let p = &self.ty.poly_structs[ps.0 as usize];
                (p.lit.id, p.name)
            };
            let global = self.generic_struct_info_global(key, name, desc, span)?;
            let v = f.b.global_addr(global);

            return Ok(Operand::Value {
                ty: self.ty.types.pointer(desc),
                val: v,
            });
        }

        let ty = self.operand_as_type(op, arg.value.span)?;

        let info_ty = self.type_info_struct_type(ty, span)?;
        let ptr = self.ty.types.pointer(info_ty);
        let global = self.type_info_global(ty, span)?;
        let v = f.b.global_addr(global);

        Ok(Operand::Value {
            ty: ptr,
            val: v,
        })
    }

    /// `is_constant(x)`.
    fn builtin_is_constant(&mut self, scope: ScopeId, arg: &ast::Arg) -> Result<Operand> {
        let op = self.check_expr_no_emit(scope, &arg.value)?;
        let constant = op.is_const()
            || matches!(op, Operand::Procs(_))
            || self.is_constant_pointer(scope, &arg.value, &op);

        Ok(Operand::bool(constant))
    }

    /// `initializer_of(T)`: the type's initializer procedure, or null when it has none.
    fn builtin_initializer_of(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        arg: &ast::Arg,
        span: Span,
    ) -> Result<Operand> {
        let ty = self.eval_type_in(f, scope, &arg.value)?;
        let proc = self.initializer_proc(ty, span)?;

        // A type that is all zeroes by default has no initializer (`#if initializer_of(T)`).
        if matches!(self.default_initializer(ty, span), Ok(None)) {
            return Ok(Operand::Const {
                ty: proc.1,
                value: Value::Null,
                untyped: false,
                origin: Origin::Computed,
            });
        }

        Ok(Operand::Value {
            ty: proc.1,
            val: f.b.func_addr(proc.0),
        })
    }

    /// `offset_of(T, "member")` and `offset_of(T.member)`.
    fn builtin_offset_of(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        arg: &ast::Arg,
        args: &[ast::Arg],
        span: Span,
    ) -> Result<Operand> {
        // `offset_of(T, "member")` or `offset_of(T.member)`; the member may be a dotted
        // path (`"inner.x"`) and may come from a `using` member.
        let named: Arc<[u8]>;
        // Where each name of the path is written: inside the string, or the `.member`. Only an
        // editor session records them; a compile has no use for the spans.
        let noting = self.ed.is_live();
        let mut written: Vec<Span> = Vec::new();
        let (ty, path) = if let Some(second) = args.get(1) {
            let ty = self.eval_type_in(f, scope, &arg.value)?;

            named = match self.check_expr_no_emit(scope, &second.value)? {
                Operand::Const {
                    value: Value::String(s),
                    ..
                } => s,
                _ => {
                    return err(
                        Code::CallMemberNameOffset,
                        second.value.span,
                        "the member name of `offset_of` must be a constant string",
                    );
                }
            };

            let path = String::from_utf8_lossy(&named);
            let literal = second.value.span;

            // A string with no escapes has each name at a fixed place inside its quotes.
            if noting
                && self
                    .src
                    .sources
                    .snippet(literal)
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    == Some(&*path)
            {
                let mut at = literal.start as usize + 1;

                for part in path.split('.') {
                    written.push(Span::new(literal.file, at, at + part.len()));
                    at += part.len() + 1;
                }
            }

            (ty, path)
        } else {
            let E::Member(base, field) = &arg.value.kind else {
                return err(
                    Code::CallOffsetTakesType,
                    arg.value.span,
                    "`offset_of` takes `(Type, \"member\")` or `Type.member`",
                );
            };
            let ty = self.eval_type_in(f, scope, base)?;

            if noting {
                written.push(field.span);
            }

            (ty, field.name.as_str().into())
        };
        let mut offset = 0u64;
        let mut cur = ty;

        for (n, part) in path.split('.').enumerate() {
            if let Some(&at) = written.get(n) {
                self.ide_note_member_use(at, cur, Sym::intern(part));
            }

            if let Some((o, t)) = self.member_offset(cur, part, span)? {
                offset += o;
                cur = t;
            } else {
                let tn = self.ty.types.name(cur);

                return err(
                    Code::CallNoMemberFixed,
                    span,
                    format!("`{tn}` has no member `{part}` at a fixed offset"),
                );
            }
        }

        if self.ty.types.layout_varies(ty, true, true) {
            self.epochs.target_reads += 1;
        }

        Ok(Operand::Const {
            ty: TypeId::S64,
            value: Value::Int(offset as i128),
            untyped: true,
            origin: Origin::Computed,
        })
    }

    /// `is_value_type(T)`.
    fn builtin_is_value_type(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        arg: &ast::Arg,
        span: Span,
    ) -> Result<Operand> {
        let ty = self.eval_type_in(f, scope, &arg.value)?;
        let v = self.is_value_type(ty, span)?;

        Ok(Operand::bool(v))
    }

    /// Whether copying a value of `ty` byte for byte copies all of it: no pointers, strings,
    /// array views, resizable arrays, procedures, `Any`, `Type` or `Code` inside.
    pub(super) fn is_value_type(&mut self, ty: TypeId, span: Span) -> Result<bool> {
        let ty = self.ty.types.repr(ty);

        Ok(match self.ty.types.kind(ty).clone() {
            TypeKind::Void
            | TypeKind::Bool
            | TypeKind::Int {
                ..
            }
            | TypeKind::Float {
                ..
            }
            | TypeKind::WideFloat(_)
            | TypeKind::WideInt {
                ..
            } => true,
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(_),
            } => self.is_value_type(elem, span)?,
            TypeKind::Struct(s) => {
                self.layout_struct(s, span)?;
                let fields: Vec<TypeId> = self
                    .ty
                    .types
                    .struct_info(s)
                    .fields
                    .iter()
                    .map(|f| f.ty)
                    .collect();

                for t in fields {
                    if !self.is_value_type(t, span)? {
                        return Ok(false);
                    }
                }

                true
            }
            _ => false,
        })
    }

    /// Check the base of a member access, where `Struct.field` still names the field's type.
    fn check_member_base(&mut self, scope: ScopeId, base: &ast::Expr) -> Result<Operand> {
        self.pr.member_base = Some(base.span);
        self.check_expr_no_emit(scope, base)
    }

    /// Check an expression only for its type; any IR it emits is discarded.
    /// Argument of `type_of`/`size_of`: `Struct.field` names the field's type
    /// there, without a value.
    pub(super) fn type_field_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        if let E::Member(base, field) = &expr.kind
            && let Ok(Operand::Type(t)) = self.check_member_base(scope, base)
            && self
                .ty
                .types
                .as_struct(self.ty.types.repr_struct(t))
                .is_some()
            && self.struct_constant(t, field.name)?.is_none()
        {
            if let Some(ty) = self.pending_struct_field_type(t, field.name, expr.span)? {
                return Ok(Some(ty));
            }

            if let Some((_, fty)) = self.find_member(t, field.name, expr.span)? {
                return Ok(Some(fty));
            }
        }

        Ok(None)
    }

    /// `type_of(x)` inside a procedure nested in a struct: `x` is a field of that struct, which
    /// has a type though not a value.
    pub(super) fn enclosing_struct_field_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        if let E::Ident(name) = &expr.kind {
            if let Some(ty) = self.struct_field_type(scope, *name, expr.span)? {
                return Ok(Some(ty));
            }

            let mut s = Some(scope);

            while let Some(sid) = s {
                if let ScopeKind::Struct(t) = self.scope(sid).kind
                    && self.ty.types.as_struct(t).is_none_or(|s| {
                        self.ty.types.struct_info(s).layout != crate::types::LayoutState::InProgress
                    })
                    && let Some((_, fty)) = self.find_member(t, *name, expr.span)?
                {
                    return Ok(Some(fty));
                }

                s = self.scope(sid).parent;
            }
        }

        Ok(None)
    }

    /// A throwaway function context for checking code whose output is discarded.
    pub(in crate::sema) fn scratch_ctx(&self, scope: ScopeId) -> FnCtx {
        let file = self.scope_file(scope);
        let mut scratch = FnCtx::new(
            String::new(),
            ir::Sig {
                params: vec![Ty::Ptr],
                returns: vec![],
                conv: ir::Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
            file,
        );

        scratch.take_context_param(scratch.b.param(0));
        scratch.type_only = true;
        scratch
    }

    /// `#code,typed expr` is typechecked in the scope it is written in.
    pub(in crate::sema) fn check_typed_code(
        &mut self,
        scope: ScopeId,
        body: &ast::CodeBody,
        span: Span,
    ) -> Result<()> {
        match body {
            ast::CodeBody::Expr(expr) => {
                self.check_expr_no_emit(scope, expr)?;
            }
            ast::CodeBody::Null(_) => {}
            ast::CodeBody::Stmt(_) | ast::CodeBody::Block(_) => {
                return err_help(
                    Code::CodeTypedTakesExpression,
                    span,
                    "`#code,typed` takes an expression, not a statement or a block",
                    "leave out `,typed` for a statement or a block",
                );
            }
        }

        Ok(())
    }

    /// Checks `expr` in a scratch function context that discards whatever it emits, and returns its operand. Used to learn an expression's type or constant value.
    pub fn check_expr_no_emit(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<Operand> {
        let mut scratch = self.scratch_ctx(scope);
        self.check_expr(&mut scratch, scope, expr, None)
    }

    /// Instantiate polymorphic `proc` so that it has procedure type `target`, as when a
    /// polymorphic procedure is passed to a parameter of procedure type: the target's
    /// parameter types play the role of call arguments.
    pub fn instantiate_for_proc_type(
        &mut self,
        proc: ProcId,
        target: TypeId,
        span: Span,
    ) -> Option<ProcId> {
        let TypeKind::Proc(info) = self.ty.types.kind(target).clone() else {
            return None;
        };
        let inst = self.proc_for_param_types(proc, &info.params, span)?;
        let ty = self.proc_type(inst, span).ok()?;

        (ty == target || self.ty.proc_types_compatible(ty, target)).then_some(inst)
    }

    /// The type of a polymorphic procedure for compile-time inspection (`type_of(poly)`):
    /// a parameter or result that depends on a type variable is shown as `$` (inside a
    /// pointer, `*$`); the rest keeps its type. Baked parameters keep their position.
    pub(in crate::sema) fn poly_proc_type(&mut self, proc: ProcId) -> TypeId {
        let header = self.proc(proc).lit.header.clone();
        let scope = self.proc(proc).scope;

        self.poly_header_type(scope, &header)
    }

    /// The shape `#type (value: *$T)` names: a procedure type whose parts that depend on a type
    /// variable stand for any type. It matches types and is not itself a value, so it is
    /// recorded as a pattern. As the argument of a polymorphic struct it makes one instance,
    /// the same one wherever the same shape is written.
    pub(in crate::sema) fn poly_shape_alias(
        &mut self,
        scope: ScopeId,
        header: &ast::ProcHeader,
    ) -> TypeId {
        let ty = self.poly_header_type(scope, header);

        self.ty.poly_aliases.insert(ty);
        ty
    }

    /// The type of a header that has type variables (`type_of(poly)`, or a `#type` alias with
    /// `$T` in it), with the parts that depend on them shown as `$`.
    pub(in crate::sema) fn poly_header_type(
        &mut self,
        scope: ScopeId,
        header: &ast::ProcHeader,
    ) -> TypeId {
        let mut params = Vec::new();
        let mut variadic = None;

        for p in &header.params {
            let mut ty = match (&p.ty, &p.default) {
                (Some(t), _) => self.poly_shape_type(scope, t),
                (None, Some(d)) if matches!(d.kind, E::CallerCode) => TypeId::CODE,
                (None, Some(d)) if matches!(d.kind, E::ScopeValue(ast::ScopeValue::Caller)) => {
                    TypeId::SCOPE
                }
                (None, Some(d)) if matches!(d.kind, E::CallerLocation) => self
                    .preload_type(PreludeType::SourceCodeLocation, d.span)
                    .unwrap_or(TypeId::POLY_PARAM),
                (None, Some(d)) => {
                    self.check_expr_no_emit(scope, d)
                        .map_or(TypeId::POLY_PARAM, |op| match op {
                            Operand::Const {
                                ty,
                                value,
                                untyped: true,
                                ..
                            } => self.ty.default_untyped(ty, &value),
                            other => other.ty(),
                        })
                }
                (None, None) => TypeId::POLY_PARAM,
            };

            if p.variadic {
                variadic = Some(params.len());
                ty = self.ty.types.array(ty, ArrayKind::View);
            }

            params.push(ty);
        }

        let returns: Vec<TypeId> = header
            .returns
            .iter()
            .filter_map(|r| match &r.ty {
                Some(t) => Some(self.poly_shape_type(scope, t)),
                None => r.default.as_ref().map(|_| TypeId::POLY_PARAM),
            })
            .filter(|&t| t != TypeId::VOID)
            .collect();

        self.ty
            .types
            .intern(TypeKind::Proc(Arc::new(crate::types::ProcType {
                params,
                returns,
                variadic,
                c_varargs: false,
                c_call: header.flags.c_call(),
                no_context: false,
                non_pod_return: false,
                cpp_method: false,
            })))
    }

    /// The type of a procedure whose signature has not been resolved, from the header's shape
    /// alone (every parameter and result is `$`): evaluating the real types here could lay out
    /// or run code too early. Type info lists such a procedure by name with this type.
    pub(in crate::sema) fn header_shape_type(&mut self, proc: ProcId) -> TypeId {
        let header = self.proc(proc).lit.header.clone();
        let mut variadic = None;
        let params = header
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if p.variadic {
                    variadic = Some(i);
                    self.ty.types.array(TypeId::POLY_PARAM, ArrayKind::View)
                } else {
                    TypeId::POLY_PARAM
                }
            })
            .collect();
        let returns = header.returns.iter().map(|_| TypeId::POLY_PARAM).collect();

        self.ty
            .types
            .intern(TypeKind::Proc(Arc::new(crate::types::ProcType {
                params,
                returns,
                variadic,
                c_varargs: false,
                c_call: header.flags.c_call(),
                no_context: false,
                non_pod_return: false,
                cpp_method: false,
            })))
    }

    /// A type expression of a polymorphic header as far as it is known: the parts that depend
    /// on a type variable become `$`.
    pub(super) fn poly_shape_type(&mut self, scope: ScopeId, ty: &ast::Expr) -> TypeId {
        if !procs::has_poly(ty) {
            return self.eval_type(scope, ty).unwrap_or(TypeId::POLY_PARAM);
        }

        match &ty.kind {
            E::Unary(ast::UnOp::Star, inner) => {
                let inner = self.poly_shape_type(scope, inner);
                self.ty.types.pointer(inner)
            }
            E::ArrayType {
                size: ast::ArraySize::Fixed(_),
                elem,
            } => {
                let elem = self.poly_shape_type(scope, elem);
                self.ty.types.array(elem, ArrayKind::Fixed(0))
            }
            _ => TypeId::POLY_PARAM,
        }
    }

    /// The instance of `proc` (or `proc` itself) callable with arguments of the given types.
    pub fn proc_for_param_types(
        &mut self,
        proc: ProcId,
        params: &[TypeId],
        span: Span,
    ) -> Option<ProcId> {
        let scope = self.proc(proc).scope;
        let scratch = self.scratch_ctx(scope);
        let placeholder = scratch.b.param(0);
        let args: Vec<CallArg> = params
            .iter()
            .map(|&ty| CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(Operand::Value {
                    ty,
                    val: placeholder,
                }),
                span,
                scope,
                written: None,
                own: OwnType::Unknown,
            })
            .collect();

        Some(self.match_candidate(proc, &args, span).ok()?.proc)
    }

    /// Checks `#procedure_of_call call`: returns the procedure, as `Operand::Procs`, that the call would invoke, without emitting a call. Only the argument types matter.
    ///
    /// Fails when `call` is not a call (`CallProcedureNeedsExpression`), its callee is not a procedure (`CallProcedureNeedsProcedure`), or no overload accepts the arguments (`CallNoProcedureMatches`).
    pub fn check_procedure_of_call(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        call: &ast::Expr,
    ) -> Result<Operand> {
        let E::Call {
            callee,
            args,
            ..
        } = &call.kind
        else {
            return Err(Box::new(
                Diagnostic::new(
                    Code::CallProcedureNeedsExpression,
                    call.span,
                    "`#procedure_of_call` needs a call expression",
                )
                .with_help("write the call after the directive: `#procedure_of_call f(1)`"),
            ));
        };
        let callee_op = self.check_expr(f, scope, callee, None)?;
        let Operand::Procs(procs) = callee_op else {
            return Err(Box::new(
                Diagnostic::new(
                    Code::CallProcedureNeedsProcedure,
                    callee.span,
                    "`#procedure_of_call` needs a call to a procedure",
                )
                .with_help(
                    "it names the procedure a call would run, so the callee cannot be a variable",
                ),
            ));
        };
        // Only the argument types matter: runtime locals are fine in a constant.
        let mut scratch = self.scratch_ctx(scope);
        let call_args = self.precheck_args(&mut scratch, scope, args)?;

        // The overload a call would run, ranked as a call ranks it.
        let (best, _) = self.rank_candidates(&procs, &call_args, call.span);

        if !best.is_empty() {
            let (chosen, _) = self.choose_candidate(best, &call_args, call.span, scope)?;

            if let Some(place) = self.typed_place(f, scope) {
                let typed = TypedCall {
                    callee: chosen.proc,
                    args: self.sorted_args(&chosen, &call_args, call.span)?,
                    expansion: None,
                };

                self.meta
                    .typed
                    .record_call(place, call.id, typed, f.type_only);
            }

            return Ok(Operand::Procs(vec![chosen.proc]));
        }

        let mut d = Diagnostic::new(
            Code::CallNoProcedureMatches,
            call.span,
            "no procedure matches the arguments of this call",
        );

        for &p in &procs {
            d = d.with_note(self.proc(p).span, "this one does not accept them");
        }

        Err(Box::new(d))
    }
}
