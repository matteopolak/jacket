//! Module parameters and program parameters: declaring them, binding arguments and checking their contracts.
use std::path::Path;

use crate::diagnostics::Code;
use crate::sema::convert::Site;
use crate::sema::lower::Origin;
use crate::sema::scope::EntityKind;
use crate::sema::{
    Arc, Compiler, Diagnostic, EntityId, ModuleId, Result, ScopeId, Span, Sym, TypeId, Value, ast,
    err, ir, lower, procs, scope,
};

/// A module-owned header contract, evaluated in its declaring file namespace.
/// Registration must not consume a default while an importing type is forming.
pub struct ParameterContract {
    pub(super) entity: EntityId,
    pub(super) check: ContractCheck,
    pub(super) scope: ScopeId,
    pub(super) state: ParameterContractState,
}

pub(super) enum ContractCheck {
    /// The parameter's polymorphic type, matched against its value.
    Pattern(ast::Expr),
    /// A literal given to a parameter whose type may be one the module declares after its
    /// header: converted once those declarations are there.
    Literal {
        /// The parameter's place in `#module_parameters`, which names an argument given
        /// without a name.
        position: usize,
        from: TypeFrom,
        own_type: bool,
    },
}

#[derive(Clone)]
pub(super) enum TypeFrom {
    Written(ast::Expr),
    /// `E := Kind.X`: the parameter has the default's type, when that is an enum.
    EnumDefault(ast::Expr),
}

pub(super) enum ParameterContractState {
    Waiting,
    Checking,
    Checked,
    Failed(Box<Diagnostic>),
}

/// Marks an import argument `.Member` whose type comes from the module parameter.
pub(in crate::sema) const INFERRED_PARAM: &str = "\0inferred.";

impl Compiler {
    /// Record the named parameters of an import so a program parameter among them reaches
    /// the module's shared instance before the import itself is resolved.
    pub(super) fn note_program_params(&mut self, file_scope: ScopeId, import: &ast::Import) {
        if Some(self.scope(file_scope).module) != self.ns.main_module {
            return;
        }

        let Some(start) = import.program_params_start else {
            return;
        };
        let arguments = &import.params[start..];
        let ast::ImportSource::Module(name) = &import.source else {
            return;
        };

        if arguments.iter().all(|a| a.name.is_none()) {
            return;
        }

        let file = self.scope_file(file_scope);
        let Some(entry) = self.find_module(name, &self.file_dir(file)) else {
            return;
        };
        let path = self.src.canon(&entry);

        for arg in arguments {
            if let Some(n) = arg.name {
                self.ns.program_param_settings.push((
                    path.clone(),
                    n.name,
                    arg.value.clone(),
                    file_scope,
                ));
            }
        }

        let loaded: Vec<ModuleId> = self
            .ns
            .module_cache
            .iter()
            .filter(|((p, _), _)| *p == path)
            .map(|(_, &id)| id)
            .collect();

        for id in loaded {
            self.apply_program_params(id);
        }
    }

    /// Give a module instance's not-yet-used program parameters the values imports set.
    pub(in crate::sema) fn apply_program_params(&mut self, module: ModuleId) {
        let Some(path) = self.ns.modules[module.0 as usize].path.clone() else {
            return;
        };
        let path = self.src.canon(&path);

        for (p, name, value, scope) in self.ns.program_param_settings.clone() {
            if p != path
                || !self.ns.modules[module.0 as usize]
                    .program_params
                    .contains(&name)
            {
                continue;
            }

            let entity = self.ns.modules[module.0 as usize]
                .param_entities
                .iter()
                .copied()
                .find(|&e| self.entity(e).name == name);
            let Some(entity) = entity else {
                continue;
            };

            if !matches!(self.entity(entity).state, scope::EntityState::Unresolved) {
                continue;
            }

            // The value is evaluated where the import wrote it; a written parameter type
            // would not resolve there, so typed parameters wait for the import itself.
            if let EntityKind::Decl {
                decl, ..
            } = &mut self.entity_mut(entity).kind
                && decl.ty.is_none()
            {
                Arc::make_mut(decl).value = value.into();
                self.entity_mut(entity).home = scope;
            }
        }
    }

    /// The loaded instance of the module at `path` when `params` only set its program
    /// parameters; their values are applied to it. A parameter the module already used
    /// with a different value is an error.
    pub(super) fn program_instance(
        &mut self,
        path: &Path,
        params: &[(Sym, Value, TypeId)],
        span: Span,
        import: Option<&ast::Import>,
    ) -> Result<Option<ModuleId>> {
        let Some(id) = self
            .ns
            .module_cache
            .iter()
            .filter(|((p, _), _)| p == path)
            .map(|(_, &id)| id)
            // The instance a plain `#import` gets: one with ordinary parameters set is another.
            .filter(|id| {
                let m = &self.ns.modules[id.0 as usize];
                sets_only(&m.params, &m.program_params)
            })
            .min_by_key(|id| id.0)
        else {
            return Ok(None);
        };
        let module = &self.ns.modules[id.0 as usize];

        if !sets_only(params, &module.program_params) {
            return Ok(None);
        }

        if let Some(import) = import {
            self.validate_or_queue_import_groups(id, import)?;
        }

        self.ns.module_load_result(id)?;

        for (name, value, ty) in params {
            let entity = self.ns.modules[id.0 as usize]
                .param_entities
                .iter()
                .copied()
                .find(|&e| self.entity(e).name == *name);
            let Some(entity) = entity else {
                continue;
            };

            if let scope::EntityState::Done(resolved) = &self.entity(entity).state {
                let same =
                    matches!(resolved, scope::Resolved::Const { value: v, .. } if v == value);

                if !same {
                    return err(
                        Code::ModuleParameterInvalid,
                        span,
                        format!(
                            "module parameter `{name}` is set here after the module already used another value"
                        ),
                    );
                }

                continue;
            }

            // An import may have bound the value without resolving the entity
            // yet. Deferred contract checking must not let a later importer
            // overwrite that explicit binding merely because it is still lazy.
            if let EntityKind::Const {
                value: bound, ..
            } = &self.entity(entity).kind
            {
                if bound != value {
                    return err(
                        Code::ModuleParameterInvalid,
                        span,
                        format!(
                            "module parameter `{name}` is set here after the module already used another value"
                        ),
                    );
                }

                continue;
            }

            self.entity_mut(entity).kind = EntityKind::Const {
                value: value.clone(),
                ty: *ty,
            };
        }

        Ok(Some(id))
    }

    pub(super) fn declare_module_parameter(
        &mut self,
        scope: ScopeId,
        module: ModuleId,
        position: usize,
        param: &ast::Param,
        eval_scope: ScopeId,
    ) -> Result<()> {
        let Some(name) = param.name else {
            return err(
                Code::ModuleParameterInvalid,
                param.span,
                "module parameter needs a name",
            );
        };
        let provided = self.ns.modules[module.0 as usize]
            .params
            .iter()
            .find(|(n, ..)| *n == name.name || n.as_str() == format!("${position}"))
            .map(|(n, v, ty)| (*n, v.clone(), *ty));
        let own_type = provided.as_ref().is_some_and(|&(n, ..)| {
            let mark = own_type_mark(n);

            self.ns.modules[module.0 as usize]
                .params
                .iter()
                .any(|&(m, ..)| m == mark)
        });
        let written = provided.as_ref().and_then(|&(n, ..)| {
            let mark = written_mark(n);

            self.ns.modules[module.0 as usize]
                .params
                .iter()
                .find_map(|(m, v, _)| match v {
                    Value::Int(n) if *m == mark => Some(*n),
                    _ => None,
                })
        });
        let provided = provided.map(|(_, v, ty)| (v, ty));
        let decl = Arc::new(ast::Decl {
            id: ast::AstId::fresh(),
            names: crate::few::Few::one(name),
            kind: ast::DeclKind::Const,
            // `X: $I/interface T = v` takes its type from the value.
            ty: param
                .ty
                .clone()
                .filter(|t| !procs::has_poly(t))
                .or_else(|| literal_sized_type(param)),
            value: param.default.clone().into(),
            using: false,
            as_: false,
            backtick: false,
            notes: ast::Notes::default(),
            span: param.span,
            rare: None,
        });
        let id = self.add_entity(
            scope,
            name.name,
            name.span,
            EntityKind::Decl {
                decl,
                index: 0,
            },
            false,
        );

        // Parameter storage belongs to the module; its declaration expressions
        // retain the lexical file environment, just like ordinary declarations.
        self.entity_mut(id).home = eval_scope;
        self.ns.modules[module.0 as usize].param_entities.push(id);
        // Another build can set it, so a value made from it follows the build.
        self.epochs.target_made.insert(id);
        self.ns.modules[module.0 as usize].arguments_validated = false;

        if let Some((Value::String(text), _)) = &provided
            && let Some(member) = std::str::from_utf8(text)
                .ok()
                .and_then(|t| t.strip_prefix(INFERRED_PARAM))
        {
            // Typecheck `.Member` against the parameter's declared type.
            let EntityKind::Decl {
                decl, ..
            } = &mut self.entity_mut(id).kind
            else {
                unreachable!()
            };
            let decl = Arc::make_mut(decl);

            // `P := Kind.A` has no written type: use the default's (`type_of(Kind.A)`).
            if decl.ty.is_none()
                && let Some(default) = decl.value.take()
            {
                let span = default.span;

                decl.ty = Some(ast::Expr {
                    kind: ast::ExprKind::Call {
                        callee: Box::new(ast::Expr {
                            kind: ast::ExprKind::Ident(
                                Sym::intern("type_of"),
                                crate::ast::AstId::fresh(),
                            ),
                            span,
                            parens: None,
                            id: crate::ast::AstId::fresh(),
                        }),
                        args: vec![ast::Arg {
                            name: None,
                            target: None,
                            context: false,
                            spread: false,
                            value: default,
                        }]
                        .into(),
                        hint: ast::CallHint::None,
                        id: crate::ast::AstId::fresh(),
                    },
                    span,
                    parens: None,
                    id: crate::ast::AstId::fresh(),
                });
            }

            let span = param.span;
            let member_expr = |name: &str| ast::Expr {
                kind: ast::ExprKind::InferredMember(ast::Ident {
                    name: Sym::intern(name),
                    span,
                }),
                span,
                parens: None,
                id: crate::ast::AstId::fresh(),
            };
            let mut names = member.split('|');
            let first = member_expr(names.next().unwrap_or_default());

            decl.value
                .set(Some(names.fold(first, |left, name| ast::Expr {
                    kind: ast::ExprKind::Binary(
                        ast::BinOp::BitOr,
                        Box::new(left),
                        Box::new(member_expr(name)),
                    ),
                    span,
                    parens: None,
                    id: crate::ast::AstId::fresh(),
                })));

            return Ok(());
        }

        if let Some((value, _)) = &provided
            && let Some(wanted) = self.module_param_class(param, eval_scope)?
        {
            let given = ValueClass::of_value(value);
            let fits = given == Some(wanted)
                || wanted == ValueClass::Float && given == Some(ValueClass::Integer);
            let other = match value {
                Value::Proc(_) => Some("a procedure"),
                Value::Type(_) => Some("a type"),
                _ => None,
            };
            let given = given.map(|g| g.to_string()).or(other.map(String::from));

            if !fits && let Some(given) = given {
                let mut error = crate::diagnostics::Diagnostic::new(
                    Code::ModuleParameterInvalid,
                    param.span,
                    format!(
                        "module parameter `{}` expects {wanted}, but the import gives {given}",
                        name.name
                    ),
                );
                let import = self.ns.modules[module.0 as usize].argument_span;

                if import != Span::NONE {
                    error = error.with_note(import, "imported here");
                }

                return Err(Box::new(error));
            }
        }

        // `NAME := 1.5` is a float, so an import that gives an integer gives that float.
        let provided = match provided {
            Some((Value::Int(i), _))
                if param.ty.is_none()
                    && param.default.as_ref().and_then(ValueClass::of_literal)
                        == Some(ValueClass::Float) =>
            {
                Some((Value::float(i as f64), TypeId::VOID))
            }
            other => other,
        };

        if let Some((value, ty)) = provided {
            self.entity_mut(id).written = written.map(|n| self.ty.written.add(n));

            if let Some(from) = self.literal_checked_later(param, &value, eval_scope) {
                let later = matches!(from, TypeFrom::Written(_));

                self.ns.modules[module.0 as usize]
                    .parameter_contracts
                    .push(ParameterContract {
                        entity: id,
                        check: ContractCheck::Literal {
                            position,
                            from,
                            own_type,
                        },
                        scope: eval_scope,
                        state: ParameterContractState::Waiting,
                    });

                if later {
                    return Ok(());
                }
            }

            // Convert the original constant rather than reconstructing a literal AST:
            // reconstruction loses lexical precision, relocation identity and declared types.
            if let Some(target) = param.ty.as_ref().filter(|t| !procs::has_poly(t)) {
                let expected = self.eval_type(eval_scope, target)?;

                self.convert_module_argument(
                    (id, eval_scope),
                    (value, ty, own_type),
                    expected,
                    param.span,
                )?;

                return Ok(());
            }

            // A parameter without a written type is a constant like `NAME :: value`: given an
            // untyped number it stays untyped, so `MAX_FRAMES := 3` passes to a `u64`.
            let own_type = own_type && param.ty.is_none();
            let untyped = own_type
                || ty == TypeId::VOID
                    && param.ty.is_none()
                    && matches!(value, Value::Int(_) | Value::Float(_));
            let entity = self.entity_mut(id);

            entity.kind = EntityKind::Const {
                value,
                ty,
            };
            entity.untyped_const = untyped;
            entity.own_type = own_type;

            // A typed constant is one number.
            if !untyped {
                entity.written = None;
            }
        }

        Ok(())
    }

    /// Make the parameter `id` the constant the import's `value` converts to as an `expected`.
    fn convert_module_argument(
        &mut self,
        (id, eval_scope): (EntityId, ScopeId),
        (value, ty, own_type): (Value, TypeId, bool),
        expected: TypeId,
        span: Span,
    ) -> Result<()> {
        let actual = if ty == TypeId::VOID {
            self.type_of_value(&value)?
        } else {
            ty
        };
        // Only a number the import gives without a type converts as a literal would:
        // any other value already has the type it shows (`#code main` is `Code`).
        let untyped =
            own_type || ty == TypeId::VOID && matches!(value, Value::Int(_) | Value::Float(_));
        let written = self.entity(id).written;
        let mut f = self.thunk_ctx(ir::FuncOrigin::ConstInit, self.scope_file(eval_scope));
        let op = self.convert(
            &mut f,
            lower::Operand::Const {
                ty: actual,
                value,
                untyped,
                origin: match written {
                    Some(n) => Origin::Unsigned(n),
                    None if own_type => Origin::Run,
                    None => Origin::Computed,
                },
            },
            expected,
            Site::opaque(span),
        )?;
        let op = if op.is_const() {
            op
        } else {
            self.run_thunk(f, op, span)?
        };
        let Some(value) = op.const_value() else {
            return err(
                Code::ModuleParameterInvalid,
                span,
                "module parameter conversion did not produce a constant",
            );
        };

        let entity = self.entity_mut(id);

        entity.kind = EntityKind::Const {
            value,
            ty: expected,
        };
        // What was answered about it before was about the number the import wrote.
        entity.state = scope::EntityState::Unresolved;
        // It has the parameter's type now, and is no longer the number the import wrote.
        entity.untyped_const = false;
        entity.own_type = false;
        entity.complement = false;
        entity.written = None;

        Ok(())
    }

    /// Where the type of `param`, given the literal `value`, is found once the module's
    /// declarations are there.
    fn literal_checked_later(
        &mut self,
        param: &ast::Param,
        value: &Value,
        scope: ScopeId,
    ) -> Option<TypeFrom> {
        ValueClass::of_value(value)?;

        match (&param.ty, &param.default) {
            (Some(ty), _) if !procs::has_poly(ty) => self
                .eval_type(scope, ty)
                .is_err_and(|error| error.code == Code::UnknownIdentifier)
                .then(|| TypeFrom::Written(ty.clone())),
            (None, Some(default))
                if matches!(
                    default.kind,
                    ast::ExprKind::Member(..) | ast::ExprKind::Binary(..)
                ) =>
            {
                Some(TypeFrom::EnumDefault(default.clone()))
            }
            _ => None,
        }
    }

    /// The contract of [`ContractCheck::Literal`].
    fn check_literal_argument(
        &mut self,
        (id, eval_scope): (EntityId, ScopeId),
        position: usize,
        from: &TypeFrom,
        own_type: bool,
    ) -> Result<()> {
        // What the import gives, not what the constant made of it: a number without a type
        // converts as it does in a declaration.
        let name = self.entity(id).name;
        let module = self.scope(self.entity(id).scope).module;
        let (value, ty) = self.ns.modules[module.0 as usize]
            .params
            .iter()
            .find(|(n, ..)| *n == name || n.as_str() == format!("${position}"))
            .map(|(_, v, ty)| (v.clone(), *ty))
            .expect("the import gives this parameter");
        let wanted = match from {
            TypeFrom::Written(written) => self.eval_type(eval_scope, written)?,
            TypeFrom::EnumDefault(default) => match self.enum_named_by(eval_scope, default)? {
                // A member of that enum is what the parameter has already.
                Some(wanted) if wanted != ty => wanted,
                _ => return Ok(()),
            },
        };
        let span = self.entity(id).span;

        self.convert_module_argument((id, eval_scope), (value, ty, own_type), wanted, span)
    }

    /// The enum `default` is a value of, going by how it is written: a member (`Kind.X`) or
    /// flags joined (`Flags.A | Flags.B`), not a comparison of members, which is a `bool`. Only
    /// the name is read: a default the import replaces is never computed.
    fn enum_named_by(&mut self, scope: ScopeId, default: &ast::Expr) -> Result<Option<TypeId>> {
        match &default.kind {
            ast::ExprKind::Member(base, ..) => match self.eval_type(scope, base) {
                Ok(ty) => Ok(
                    matches!(self.ty.types.kind(ty), crate::types::TypeKind::Enum(_)).then_some(ty),
                ),
                Err(error) if error.code == Code::CircularDependency => Err(error),
                Err(_) => Ok(None),
            },
            ast::ExprKind::Binary(
                ast::BinOp::BitOr | ast::BinOp::BitAnd | ast::BinOp::BitXor,
                a,
                b,
            ) => Ok(match self.enum_named_by(scope, a)? {
                Some(ty) => Some(ty),
                None => self.enum_named_by(scope, b)?,
            }),
            _ => Ok(None),
        }
    }

    /// Records how the check of the contract at `index` came out.
    fn settle_contract(
        &mut self,
        module: ModuleId,
        index: usize,
        result: Result<()>,
    ) -> Result<()> {
        let contract = &mut self.ns.modules[module.0 as usize].parameter_contracts[index];

        match result {
            // Resolving the parameter reached an import that forwards this very parameter as
            // an argument: the import is being resolved, so check the contract again later.
            Err(error) if error.code == Code::CircularDependency => {
                contract.state = ParameterContractState::Waiting;
            }
            Ok(()) => contract.state = ParameterContractState::Checked,
            Err(error) => {
                contract.state = ParameterContractState::Failed(error.clone());
                return Err(error);
            }
        }

        Ok(())
    }

    /// Validate registered header contracts only after their declarations and
    /// program settings exist. A reentrant expansion does not restart the same
    /// contract; resolving a genuinely cyclic parameter still fails normally.
    pub(super) fn validate_parameter_contracts(&mut self, module: ModuleId) -> Result<()> {
        if self.ns.modules[module.0 as usize].loading {
            return Ok(());
        }

        self.apply_program_params(module);
        let mut index = 0;

        while index < self.ns.modules[module.0 as usize].parameter_contracts.len() {
            let contract = &self.ns.modules[module.0 as usize].parameter_contracts[index];

            match &contract.state {
                ParameterContractState::Checked | ParameterContractState::Checking => {
                    index += 1;
                    continue;
                }
                ParameterContractState::Failed(error) => return Err(error.clone()),
                ParameterContractState::Waiting => {}
            }

            let (entity, eval_scope) = (contract.entity, contract.scope);
            let pattern = match &contract.check {
                ContractCheck::Pattern(pattern) => pattern.clone(),
                ContractCheck::Literal {
                    position,
                    from,
                    own_type,
                } => {
                    let (position, from, own_type) = (*position, from.clone(), *own_type);
                    let checked = self.check_literal_argument(
                        (entity, eval_scope),
                        position,
                        &from,
                        own_type,
                    );

                    self.settle_contract(module, index, checked)?;
                    index += 1;

                    continue;
                }
            };

            self.ns.modules[module.0 as usize].parameter_contracts[index].state =
                ParameterContractState::Checking;
            let result = (|| {
                // A procedure default (`$f: (string) -> $T = parse`) is the procedure's value.
                let (value, ty) = match self.resolve_entity(entity)? {
                    scope::Resolved::Const {
                        value,
                        ty,
                    } => (value, ty),
                    scope::Resolved::Proc(p) => (Value::Proc(p), self.proc_type(p, pattern.span)?),
                    _ => {
                        return crate::sema::err_help(
                            Code::ModuleParameterMustBind,
                            pattern.span,
                            "a module parameter must bind a constant",
                            "give the parameter a default that is a constant, such as a type, a number or a procedure",
                        );
                    }
                };
                let represented = if let Value::Type(t) = value {
                    Some(t)
                } else {
                    None
                };
                let actual = if ty == TypeId::VOID {
                    self.type_of_value(&value)?
                } else {
                    ty
                };
                let mut bindings = Vec::new();

                self.match_pattern_value(&pattern, actual, &mut bindings, eval_scope, represented)?;
                let scope = self.ns.modules[module.0 as usize].scope;

                for (name, value, ty) in bindings {
                    // A name an earlier parameter declared (`$T: Type`, then `$f: () -> $T`) is
                    // not declared again: the value must be the one it already has.
                    let existing = self
                        .scope_names(scope, name)
                        .and_then(|ids| ids.iter().next().copied());

                    if let Some(existing) = existing {
                        let bound = match self.resolve_entity(existing)? {
                            scope::Resolved::Const {
                                value, ..
                            } => Some(value),
                            _ => None,
                        };

                        if bound.as_ref() != Some(&value) {
                            return err(
                                Code::ModuleParameterInvalid,
                                pattern.span,
                                match bound {
                                    Some(bound) => format!(
                                        "`{name}` is {}, but this parameter binds it to {}",
                                        bound.render(&self.ty.types, true),
                                        value.render(&self.ty.types, true)
                                    ),
                                    None => format!(
                                        "`{name}` is already declared, and is not a constant"
                                    ),
                                },
                            );
                        }

                        continue;
                    }

                    // The module's own code uses the type variable; importers do not see it.
                    let id = self.add_const(scope, name, pattern.span, value, ty);

                    self.entity_mut(id).exported = false;
                }

                Ok(())
            })();

            self.settle_contract(module, index, result)?;
            index += 1;
        }

        Ok(())
    }
}

/// The kind of value a module parameter's literal check compares: the parameter's declared type
/// (or literal default) against the constant the import gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueClass {
    Bool,
    String,
    Integer,
    Float,
}

impl ValueClass {
    fn of_type(kind: &crate::types::TypeKind) -> Option<ValueClass> {
        use crate::types::TypeKind as K;

        match kind {
            K::Bool => Some(ValueClass::Bool),
            K::String => Some(ValueClass::String),
            K::Int {
                ..
            } => Some(ValueClass::Integer),
            K::Float {
                ..
            } => Some(ValueClass::Float),
            _ => None,
        }
    }

    fn of_literal(expr: &ast::Expr) -> Option<ValueClass> {
        use ast::ExprKind as E;
        let mut expr = expr;

        while let E::Unary(ast::UnOp::Neg | ast::UnOp::Plus, inner) = &expr.kind {
            expr = inner;
        }

        match expr.kind {
            E::Bool(_) => Some(ValueClass::Bool),
            E::Str(_) => Some(ValueClass::String),
            E::Int(..) => Some(ValueClass::Integer),
            E::Float(..) => Some(ValueClass::Float),
            _ => None,
        }
    }

    fn of_value(value: &Value) -> Option<ValueClass> {
        match value {
            Value::Bool(_) => Some(ValueClass::Bool),
            Value::String(_) => Some(ValueClass::String),
            Value::Int(_) => Some(ValueClass::Integer),
            Value::Float(..) => Some(ValueClass::Float),
            _ => None,
        }
    }
}

impl std::fmt::Display for ValueClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ValueClass::Bool => "bool",
            ValueClass::String => "string",
            ValueClass::Integer => "integer",
            ValueClass::Float => "float",
        })
    }
}

impl Compiler {
    /// What a module parameter holds: its declared type, resolved in `scope` (so aliases and
    /// shadowing follow the program), else its literal default. Polymorphic, distinct, enum and
    /// other parameters are not checked here; the conversion after this reports those.
    fn module_param_class(
        &mut self,
        param: &ast::Param,
        scope: ScopeId,
    ) -> Result<Option<ValueClass>> {
        let Some(ty) = &param.ty else {
            return Ok(param.default.as_ref().and_then(ValueClass::of_literal));
        };

        if procs::has_poly(ty) {
            return Ok(None);
        }

        match self.eval_type(scope, ty) {
            Ok(ty) => Ok(ValueClass::of_type(self.ty.types.kind(ty))),
            // A type the module declares after its header is checked with the contracts.
            Err(error) if error.code == Code::UnknownIdentifier => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// `NAMES: [$N] string = .[...]`: with no import argument the parameter has the literal's
/// count, so its type is `[count] string`.
fn literal_sized_type(param: &ast::Param) -> Option<ast::Expr> {
    let (
        Some(ast::Expr {
            kind:
                ast::ExprKind::ArrayType {
                    size: ast::ArraySize::Fixed(size),
                    elem,
                },
            span,
            ..
        }),
        Some(ast::Expr {
            kind:
                ast::ExprKind::ArrayLit {
                    ty: None,
                    elems,
                },
            ..
        }),
    ) = (&param.ty, &param.default)
    else {
        return None;
    };

    if !matches!(size.kind, ast::ExprKind::PolyVar { .. }) || procs::has_poly(elem) {
        return None;
    }

    Some(ast::Expr {
        kind: ast::ExprKind::ArrayType {
            size: ast::ArraySize::Fixed(Box::new(ast::Expr {
                kind: ast::ExprKind::Int(
                    ast::Int128::new(elems.len() as u128),
                    ast::Spelling::Decimal,
                ),
                span: size.span,
                parens: None,
                id: crate::ast::AstId::fresh(),
            })),
            elem: elem.clone(),
        },
        span: *span,
        parens: None,
        id: crate::ast::AstId::fresh(),
    })
}

/// The entry that follows a module argument whose integer has a type of its own.
pub(super) fn own_type_mark(name: Sym) -> Sym {
    Sym::intern(&format!("{OWN_TYPE}{name}"))
}

/// Whether an entry of a module's arguments says something about another one.
pub(super) fn is_mark(name: Sym) -> bool {
    name.as_str().starts_with(OWN_TYPE) || name.as_str().starts_with(WRITTEN)
}

const OWN_TYPE: &str = "$own:";

/// The entry that carries an argument's second number (`Origin::Unsigned`).
pub(super) fn written_mark(name: Sym) -> Sym {
    Sym::intern(&format!("{WRITTEN}{name}"))
}

const WRITTEN: &str = "$written:";

/// Whether `params` set nothing but the module's program parameters.
pub(super) fn sets_only(params: &[(Sym, Value, TypeId)], program_params: &[Sym]) -> bool {
    params
        .iter()
        .all(|(n, ..)| is_mark(*n) || program_params.contains(n))
}
