//! Creating struct types and instantiating polymorphic structs.
use super::literals::const_operand;
use super::model::{PolyStruct, StructSource};
use crate::diagnostics::Code;
use crate::ide::Owner;
use crate::sema::TypeState;
use crate::sema::err_help;
use crate::sema::lower::{Operand, Origin};
use crate::sema::scope::{EntityKind, ScopeKind};
use crate::sema::value::PolyStructId;
use crate::sema::{
    Arc, Compiler, Diagnostic, HashMap, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, scope,
    value,
};
use crate::types::{ArrayKind, LayoutState, StructInfo, TypeKind};

/// The `#modify` of a polymorphic struct instantiated during the layout of `Context`, with the
/// arguments the instance was made from.
#[derive(Clone)]
pub(in crate::sema) struct DeferredModify {
    lit: Arc<ast::StructLit>,
    def_scope: ScopeId,
    name: Sym,
    params: Vec<(Sym, Value, TypeId)>,
    arguments: Vec<crate::sema::InstanceKeyValue>,
    span: Span,
}

impl Compiler {
    /// Is the type of `Context` being laid out right now?
    fn context_layout_in_progress(&self) -> bool {
        self.ty
            .context_type
            .and_then(|ty| self.ty.types.as_struct(ty))
            .is_some_and(|s| {
                self.ty.types.struct_info(s).layout == LayoutState::InProgress
                    || self.ty.members_collecting.contains(&s)
            })
    }

    /// The arguments of an instance as its cache key holds them.
    fn instance_arguments(
        &self,
        bindings: &[(Sym, Value, TypeId)],
    ) -> Vec<crate::sema::InstanceKeyValue> {
        bindings
            .iter()
            .map(|(_, value, ty)| crate::sema::instance_key_value(value, *ty))
            .collect()
    }

    /// Runs the `#modify` blocks of the instances made during the layout of `Context`. An
    /// instance was made from the arguments as written, so a block that rejects them, or
    /// rewrites them to others, is an error at the use that made the instance.
    ///
    /// The queue is taken for the run, since compile-time code asks for `Context` too. A block
    /// that fails stays queued with the ones after it, so the next `settle` reports it again if
    /// the first report was dropped.
    pub(in crate::sema) fn run_deferred_struct_modifies(&mut self) -> Result<()> {
        if self.ty.deferred_modifies.is_empty() || self.context_layout_in_progress() {
            return Ok(());
        }

        let queue = std::mem::take(&mut self.ty.deferred_modifies);

        for (index, item) in queue.iter().enumerate() {
            let result = self.run_deferred_struct_modify(item);

            if result.is_err() {
                let later = self.ty.deferred_modifies.split_off(0);

                self.ty.deferred_modifies = queue[index..].to_vec();
                self.ty.deferred_modifies.extend(later);

                return result;
            }
        }

        Ok(())
    }

    fn run_deferred_struct_modify(&mut self, item: &DeferredModify) -> Result<()> {
        if item.lit.modify.is_empty() {
            return Ok(());
        }

        let name = item.name;
        let modified = self.run_struct_modify(
            item.def_scope,
            name,
            &item.lit,
            item.params.clone(),
            item.span,
        )?;

        if self.instance_arguments(&modified) != item.arguments {
            return err(
                Code::ModifyRejectedArguments,
                item.span,
                format!(
                    "#modify of `{name}` changes its arguments, which `Context` already holds as written"
                ),
            );
        }

        Ok(())
    }

    /// Creates the struct type for `lit`, named `name` and written in `parent`, with `bindings` declared as constants in the struct's own scope. `poly` is set for an instance of a polymorphic struct: the struct and the argument values.
    pub fn new_struct_type(
        &mut self,
        name: Sym,
        lit: Arc<ast::StructLit>,
        parent: ScopeId,
        bindings: Vec<(Sym, Value, TypeId)>,
        poly: Option<(PolyStructId, Vec<Value>)>,
    ) -> TypeId {
        let owner = match self.scope(parent).kind {
            ScopeKind::Struct(owner) => Some(owner),
            _ => None,
        };

        for value in poly.iter().flat_map(|(_, values)| values) {
            if let Value::Proc(p) = value {
                let proc_name = self.proc(*p).name;

                self.ty.types.proc_names.insert(*p, proc_name);
            }
        }

        let ty = self.ty.types.new_struct(StructInfo {
            name,
            ast: Some(lit.id),
            // A tagged union is a struct: the tag, then the members' union.
            is_union: lit.kind == ast::StructKind::Union && lit.tag.is_none(),
            fields: Arc::from([]),
            size: 0,
            align: 1,
            under_aligned_members: false,
            layout: LayoutState::Pending,
            poly_parent: None,
            poly_args: poly
                .as_ref()
                .map_or_else(|| Arc::from([]), |(_, v)| Arc::from(v.as_slice())),
            owner,
            span: lit.span,
        });
        let module = self.scope(parent).module;
        let scope = self.new_scope(ScopeKind::Struct(ty), Some(parent), module, None);

        if poly.is_some() {
            self.note_instance_scope(scope);
        }

        for (n, v, t) in bindings {
            // A parameter is declared where it is written, so a use goes there.
            let param = lit
                .params
                .iter()
                .find(|p| p.name.is_some_and(|name| name.name == n));
            let at = param
                .and_then(|p| p.name)
                .map_or(lit.span, |name| name.span);
            // An untyped or polymorphic parameter keeps the argument's own type.
            let declared = param.is_none_or(|p| {
                p.ty.as_ref()
                    .is_some_and(|t| !crate::sema::procs::has_poly(t))
            });
            let integer = declared
                && matches!(v, Value::Int(_))
                && matches!(self.ty.types.kind(t), TypeKind::Int { .. });
            let id = self.add_const(scope, n, at, v, t);

            // An integer argument converts to the integer type a use wants when it fits, as
            // the literal it was written as would. A parameter written with a type has it.
            let entity = self.entity_mut(id);

            entity.untyped_const = integer;
            entity.own_type = integer && param.is_some();
        }

        let file_scope = scope;

        for stmt in &lit.body {
            match &stmt.kind {
                ast::StmtKind::Decl(decl) if decl.kind == ast::DeclKind::Var => {
                    for n in &decl.names {
                        self.ty
                            .field_declarations
                            .entry(scope)
                            .or_default()
                            .insert(n.name, decl.clone());
                    }
                }
                ast::StmtKind::Decl(decl) if decl.kind == ast::DeclKind::Const => {
                    for (index, n) in decl.names.iter().enumerate() {
                        self.add_entity(
                            scope,
                            n.name,
                            n.span,
                            EntityKind::Decl {
                                decl: decl.clone(),
                                index,
                            },
                            true,
                        );
                    }
                }
                // `M :: #import "Math";` names a module for the struct's own scope, so a `using M;`
                // in the body and `Struct.M` both find it like any other constant. `using M ::
                // #import` and an unnamed `#import` also make the module's names visible inside.
                ast::StmtKind::Import(import) => {
                    if let Some(name) = import.name {
                        self.add_entity(
                            scope,
                            name.name,
                            name.span,
                            EntityKind::Import(import.clone()),
                            true,
                        );
                    }

                    let filter = match (&import.using, import.name) {
                        (Some(filter), _) => Some(filter.clone()),
                        (None, None) => Some(ast::UsingFilter::None),
                        (None, Some(_)) => None,
                    };

                    if let Some(filter) = filter {
                        self.push_import(
                            scope,
                            scope::ImportEntry {
                                used: crate::sema::scope::UseFlag::default(),
                                import: import.clone(),
                                module: None,
                                loading: false,
                                failed: None,
                                from_scope: scope,
                                filter,
                            },
                        );
                    }
                }
                ast::StmtKind::StaticIf(_) => {
                    self.push_pending(
                        scope,
                        scope::Pending {
                            stmt: stmt.clone(),
                            exported: true,
                            file_scope,
                            state: scope::PendingState::Waiting,
                            blocked: None,
                            stalled_at: None,
                            stalled_misses: 0,
                            order: 0,
                            code_insert_depth: 0,
                        },
                    );
                }
                _ => {}
            }
        }

        let s = self.ty.types.as_struct(ty).unwrap();
        let has_using = |kind| {
            lit.body.iter().any(|stmt| {
                matches!(&stmt.kind, ast::StmtKind::Decl(decl) if decl.using && decl.kind == kind)
            })
        };
        let using_fields = has_using(ast::DeclKind::Var);
        let using_constants = has_using(ast::DeclKind::Const);

        self.ty.struct_asts.insert(
            s,
            StructSource {
                lit,
                using_fields,
                using_constants,
                scope,
                extra: Vec::new(),
                inits: Vec::new(),
                overrides: Vec::new(),
            },
        );
        ty
    }

    /// `Table(int, string)`: instantiate a polymorphic struct.
    /// The constant value of a polymorphic struct argument. Every declared parameter
    /// type is enforced before binding, including procedure specialization and scalar
    /// narrowing. Untyped parameters retain their compile-time value.
    pub(in crate::sema) fn struct_arg_value(
        &mut self,
        scope: ScopeId,
        op: Operand,
        ty: TypeId,
        span: Span,
    ) -> Result<Value> {
        if ty == TypeId::TYPE {
            return self.operand_as_type(op, span).map(Value::Type);
        }

        if ty != TypeId::VOID {
            return self.const_value_of_operand(scope, op, ty, span);
        }

        match op {
            Operand::Type(t) => Ok(Value::Type(t)),
            Operand::Const {
                value, ..
            } => Ok(value),
            Operand::Procs(p) if p.len() == 1 => Ok(Value::Proc(p[0])),
            other => err(
                Code::InternalError,
                span,
                format!(
                    "internal compiler error: expected a constant, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// The declared type of a polymorphic struct's value parameter (by position or name), when
    /// it can be evaluated outside the parameter scope; used to type `.MEMBER` arguments.
    pub fn poly_struct_param_type(
        &mut self,
        ps: PolyStructId,
        index: usize,
        name: Option<Sym>,
    ) -> Option<TypeId> {
        let (lit, scope) = {
            let p = &self.ty.poly_structs[ps.0 as usize];
            (p.lit.clone(), p.scope)
        };
        let param = match name {
            Some(n) => lit
                .params
                .iter()
                .find(|p| p.name.map(|i| i.name) == Some(n))?,
            None => lit.params.get(index)?,
        };
        let ty = param.ty.as_ref()?;

        self.eval_type(scope, ty).ok()
    }

    /// Whether a polymorphic struct's value parameter is declared as an array of `Code`
    /// (`$systems: [$N]Code`): an array literal argument is then typed by that element type, as
    /// its length is what binds `N`.
    pub fn poly_struct_param_is_code_array(
        &self,
        ps: PolyStructId,
        index: usize,
        name: Option<Sym>,
    ) -> bool {
        let lit = &self.ty.poly_structs[ps.0 as usize].lit;
        let param = match name {
            Some(n) => lit
                .params
                .iter()
                .find(|p| p.name.map(|i| i.name) == Some(n)),
            None => lit.params.get(index),
        };
        let Some(ast::ExprKind::ArrayType {
            size,
            elem,
        }) = param.and_then(|p| p.ty.as_ref()).map(|t| &t.kind)
        else {
            return false;
        };

        matches!(size, ast::ArraySize::Fixed(_))
            && matches!(&elem.kind, ast::ExprKind::Ident(word) if word.as_str() == "Code")
    }

    /// A constant view given for a fixed-size array pattern (`[$N] T`) as the fixed-size array of
    /// the elements it holds, whose length can bind `N`.
    fn constant_view_as_fixed(
        &mut self,
        pattern: &ast::Expr,
        op: &Operand,
        span: Span,
    ) -> Result<Option<Operand>> {
        let ast::ExprKind::ArrayType {
            size: ast::ArraySize::Fixed(_),
            ..
        } = &pattern.kind
        else {
            return Ok(None);
        };
        let Operand::Const {
            ty,
            value,
            ..
        } = op
        else {
            return Ok(None);
        };
        let Some((elem, array, count)) = self.constant_view_contents(*ty, value, span)? else {
            return Ok(None);
        };
        let fixed = self.ty.types.array(elem, ArrayKind::Fixed(count));

        Ok(Some(Operand::Const {
            ty: fixed,
            value: Value::Bytes(Arc::new(array)),
            untyped: false,
            origin: Origin::Computed,
        }))
    }

    /// A constant view argument stored where every equal view is ([`Self::const_pack`]), so
    /// arguments with the same elements key the same instance wherever they were written.
    fn shared_constant_view(&mut self, ty: TypeId, value: Value, span: Span) -> Result<Value> {
        match self.constant_view_contents(ty, &value, span)? {
            Some((elem, array, count)) => self.const_pack(elem, array, count, span),
            None => Ok(value),
        }
    }

    /// The element type, elements and count of `value` when it is a constant view of type `ty`.
    fn constant_view_contents(
        &mut self,
        ty: TypeId,
        value: &Value,
        span: Span,
    ) -> Result<Option<(TypeId, value::Aggregate, u64)>> {
        let view @ Value::Bytes(_) = value else {
            return Ok(None);
        };
        let TypeKind::Array {
            elem,
            kind: ArrayKind::View,
        } = self.ty.types.kind(ty).clone()
        else {
            return Ok(None);
        };
        let layout = self.ty.types.builtins().view;
        let mut image = value::Aggregate::zeroed(layout.size, span)?;

        self.write_value(&mut image, 0, view, ty, span)?;
        let global = self.out.program.add_global(crate::ir::Global {
            name: "constant.view".into(),
            size: layout.size,
            align: layout.align,
            init: image.bytes,
            relocs: image.relocs,
            read_only: true,
            export: None,
            section: None,
        });
        let addr = self
            .ct
            .interp
            .global_addr(&self.out.program, global)
            .map_err(|t| Box::new(Diagnostic::new(Code::RuntimeTrap, span, t.into_message())))?;
        let count = self.ct.program_u64(addr + layout.count, span)?;
        let data = self.ct.program_ptr(addr + layout.data, span)?;
        let esize = self.size_of(elem, span)?;
        let mut array = value::Aggregate::zeroed(esize.saturating_mul(count), span)?;

        for k in 0..count {
            let item = self.read_value(data + k * esize, elem, span)?;

            self.write_first_value(&mut array, k * esize, &item, elem, span)?;
        }

        Ok(Some((elem, array, count)))
    }

    /// Returns the instance of polymorphic struct `ps` for `args`, creating it on first use.
    pub fn instantiate_struct(
        &mut self,
        ps: PolyStructId,
        args: Vec<(Option<Sym>, Operand)>,
        span: Span,
    ) -> Result<TypeId> {
        self.keeping_instance_depth(|c| c.instantiate_struct_one(ps, args, span))
    }

    /// The value of the default `d` of a parameter of type `ty` of the struct `name`, bound in
    /// `param_scope`.
    fn struct_param_default(
        &mut self,
        param_scope: ScopeId,
        name: Sym,
        d: &ast::Expr,
        ty: TypeId,
    ) -> Result<Operand> {
        // The declared type lets `.FIRST` defaults find their enum.
        let expected = (ty != TypeId::VOID).then_some(ty);

        self.evaluating_parameter(name, d.span, |c| {
            let op = c.eval_const_or_run(param_scope, d, expected)?;

            // Naming a polymorphic struct as the type instantiates it.
            if ty == TypeId::TYPE
                && let Value::Type(t) = c.struct_arg_value(param_scope, op.clone(), ty, d.span)?
            {
                return Ok(Operand::Type(t));
            }

            Ok(op)
        })
    }

    fn instantiate_struct_one(
        &mut self,
        ps: PolyStructId,
        args: Vec<(Option<Sym>, Operand)>,
        span: Span,
    ) -> Result<TypeId> {
        self.check_not_stopped(span)?;
        let (name, lit, def_scope) = {
            let p = &self.ty.poly_structs[ps.0 as usize];
            (p.name, p.lit.clone(), p.scope)
        };

        if let Some(origin) = self.ty.poly_structs[ps.0 as usize].origin {
            // Name the arguments for the origin and add the baked ones.
            let mut named = Vec::new();

            for (i, (n, v)) in args.into_iter().enumerate() {
                let n = n.or_else(|| {
                    lit.params
                        .get(i)
                        .filter(|p| !p.variadic)
                        .and_then(|p| p.name)
                        .map(|p| p.name)
                });

                named.push((n, v));
            }

            for (n, value, ty) in self.ty.poly_structs[ps.0 as usize].baked.clone() {
                named.push((Some(n), const_operand(value, ty)));
            }

            return self.instantiate_struct_one(origin, named, span);
        }

        let module = self.scope(def_scope).module;
        let param_scope = self.new_scope(ScopeKind::StructParams, Some(def_scope), module, None);

        let mut values: Vec<Option<Operand>> = vec![None; lit.params.len()];
        // `struct(types: ..Type)`: the positional arguments from the variadic parameter on
        // become one constant `[] Type`.
        let variadic = lit.params.iter().position(|p| p.variadic);
        let mut pack: Vec<Operand> = Vec::new();
        let mut next = 0;

        for (n, v) in args {
            if n.is_none() && variadic.is_some_and(|vi| next >= vi) {
                pack.push(v);
                continue;
            }

            let index = if let Some(n) = n {
                lit.params
                    .iter()
                    .position(|p| p.name.map(|i| i.name) == Some(n))
                    .ok_or_else(|| Box::new(no_such_parameter(name, n, &lit, span)))?
            } else {
                let i = next;

                next += 1;
                i
            };

            if index >= values.len() {
                return err_help(
                    Code::StructTooManyArguments,
                    span,
                    format!("too many arguments for `{name}`"),
                    format!(
                        "`{name}` has {} parameter{}",
                        values.len(),
                        if values.len() == 1 {
                            ""
                        } else {
                            "s"
                        }
                    ),
                );
            }

            values[index] = Some(v);
        }

        let mut bindings = self.ty.poly_structs[ps.0 as usize].baked.clone();
        let mut key = Vec::new();
        let mut cases = Vec::new();
        // A parameter whose type names a later one (`$N: I, $I: Type = u32`) is bound after the
        // others; its bindings and key values then return to declaration order.
        let order = binding_order(&lit);
        let mut by_param = ParamBindings::new(lit.params.len());

        for &i in &order {
            let p = &lit.params[i];

            by_param.start(i, &mut bindings, &mut key);
            let pname = p.name.map_or_else(|| Sym::intern("_"), |n| n.name);

            // `x: $T`: the argument's type binds `T` (also `[$N] $T` and other patterns).
            if let Some(t) = &p.ty
                && crate::sema::procs::has_poly(t)
                && let Some(op) = values[i].clone()
            {
                // A constant view given for `[$N] T` has the fixed length it was built with.
                let op = self.constant_view_as_fixed(t, &op, span)?.unwrap_or(op);

                values[i] = Some(op.clone());
                let op = &op;
                let arg_ty = match op {
                    Operand::Const {
                        ty,
                        value,
                        untyped: true,
                        ..
                    } => self.ty.default_untyped(*ty, value),
                    Operand::Procs(procs) if procs.len() == 1 => self.proc_type(procs[0], span)?,
                    Operand::Type(_) => TypeId::TYPE,
                    other => other.ty(),
                };
                let mut found = Vec::new();
                let represented = match op.const_value() {
                    Some(Value::Type(t)) => Some(t),
                    _ => None,
                };

                self.match_pattern_value(t, arg_ty, &mut found, param_scope, represented)?;

                for (n, v, vty) in found {
                    self.add_const(param_scope, n, p.span, v.clone(), vty);
                    key.push(v.clone());
                    bindings.push((n, v, vty));
                }
            }

            let ty = match &p.ty {
                Some(t) => {
                    self.evaluating_parameter(name, t.span, |c| c.eval_type(param_scope, t))?
                }
                None => TypeId::VOID,
            };

            if Some(i) == variadic {
                let elem = if ty == TypeId::VOID {
                    TypeId::TYPE
                } else {
                    ty
                };
                let mut items = std::mem::take(&mut pack);

                if let Some(op) = values[i].take() {
                    items.insert(0, op);
                }

                let count = items.len() as u64;
                let esize = self.size_of(elem, p.span)?;
                let mut array =
                    value::Aggregate::zeroed(esize.saturating_mul(items.len() as u64), span)?;
                // A pointer to a type that is still being declared does not need its size, so
                // a case's descriptor may wait until the type exists.
                let outer = (self.ty.defer_infos, self.ty.strict_sizes);

                (self.ty.defer_infos, self.ty.strict_sizes) = (true, true);
                let written = (|| -> Result<()> {
                    for (k, op) in items.into_iter().enumerate() {
                        let v = self.struct_arg_value(param_scope, op, elem, span)?;

                        if let Value::Type(case) = v {
                            cases.push(case);
                        }

                        let v = match (v, self.ty.types.is_float(elem)) {
                            (Value::Int(i), true) => Value::float(i as f64),
                            (v, _) => v,
                        };

                        self.write_first_value(&mut array, k as u64 * esize, &v, elem, p.span)?;
                    }

                    Ok(())
                })();

                (self.ty.defer_infos, self.ty.strict_sizes) = outer;
                written?;
                let value = self.const_pack(elem, array, count, p.span)?;
                let ty = self.ty.types.array(elem, ArrayKind::View);

                self.add_const(param_scope, pname, p.span, value.clone(), ty);
                key.push(value.clone());
                bindings.push((pname, value, ty));

                continue;
            }

            // An argument that does not fit is the caller's to fix, so it is reported at the use.
            let given = values[i].is_some();
            let argument = match values[i].take() {
                Some(op) => op,
                None => match &p.default {
                    Some(d) => self.struct_param_default(param_scope, name, d, ty)?,
                    None => {
                        return err_help(
                            Code::StructMissingArgumentParameter,
                            span,
                            format!("missing argument for parameter `{pname}` of `{name}`"),
                            format!(
                                "pass it after the other arguments, or by name as `{pname} = ...`"
                            ),
                        );
                    }
                },
            };
            let argument_ty = match &argument {
                Operand::Const {
                    ty,
                    value,
                    untyped: true,
                    ..
                } => self.ty.default_untyped(*ty, value),
                other => other.ty(),
            };
            let value = self.struct_arg_value(
                param_scope,
                argument,
                ty,
                if given {
                    span
                } else {
                    p.span
                },
            )?;
            let value = match (value, self.ty.types.is_float(ty)) {
                (Value::Int(i), true) => Value::float(i as f64),
                (v, _) => v,
            };
            let value = self.shared_constant_view(ty, value, span)?;
            let ty = if ty == TypeId::VOID && argument_ty != TypeId::COMPILE_TIME {
                argument_ty
            } else if ty == TypeId::VOID {
                self.type_of_value(&value)?
            } else {
                ty
            };

            self.add_const(param_scope, pname, p.span, value.clone(), ty);
            key.push(value.clone());
            bindings.push((pname, value, ty));
        }

        by_param.finish(&mut bindings, &mut key);

        if !lit.modify.is_empty() {
            let baked = self.ty.poly_structs[ps.0 as usize].baked.len();
            let params = bindings.split_off(baked);
            // During the layout of `Context` the block cannot run (compile-time code needs the
            // `Context` being laid out), and a pointer member needs no more than the instance
            // to exist: the block runs when `Context` is complete.
            let layout_in_progress = self.context_layout_in_progress();
            let modified = if layout_in_progress {
                let arguments = self.instance_arguments(&params);

                self.ty.deferred_modifies.push(DeferredModify {
                    lit: lit.clone(),
                    def_scope,
                    name,
                    params: params.clone(),
                    arguments,
                    span,
                });
                params
            } else {
                self.run_struct_modify(def_scope, name, &lit, params, span)?
            };

            key = modified.iter().map(|(_, v, _)| v.clone()).collect();
            bindings.extend(modified);
        }

        let cache_key = bindings
            .iter()
            .map(|(_, value, ty)| crate::sema::instance_key_value(value, *ty))
            .collect::<Vec<_>>();

        if let Some(&t) = self.ty.poly_structs[ps.0 as usize]
            .instances
            .get(&cache_key)
        {
            self.ide_note_struct_instance(t);
            return Ok(t);
        }

        self.enter_instance(name, span)?;

        let frame = self.ide_enter(Owner::PolyStruct(ps));
        let t = self.new_struct_type(name, lit, def_scope, bindings, Some((ps, key.clone())));

        self.ide_leave(frame);

        if !cases.is_empty() {
            self.ty.variadic_cases.insert(t, cases);
        }

        self.ty.poly_structs[ps.0 as usize]
            .instances
            .insert(cache_key, t);
        self.ide_note_struct_instance(t);
        Ok(t)
    }
}

/// What one parameter of a polymorphic struct bound: its names and its instance key values.
type ParamBound = (Vec<(Sym, Value, TypeId)>, Vec<Value>);

/// What each parameter bound, kept apart as the parameters are bound out of declaration order
/// ([`binding_order`]) and put back in declaration order at the end.
struct ParamBindings {
    bound: Vec<ParamBound>,
    /// The parameter being bound, and the lengths of the bindings and key when it started.
    open: Option<(usize, usize, usize)>,
}

impl ParamBindings {
    fn new(params: usize) -> Self {
        Self {
            bound: vec![Default::default(); params],
            open: None,
        }
    }

    /// Starts binding parameter `i`: what was added since the last start was the previous one's.
    fn start(&mut self, i: usize, bindings: &mut Vec<(Sym, Value, TypeId)>, key: &mut Vec<Value>) {
        self.close(bindings, key);
        self.open = Some((i, bindings.len(), key.len()));
    }

    fn close(&mut self, bindings: &mut Vec<(Sym, Value, TypeId)>, key: &mut Vec<Value>) {
        if let Some((param, b, k)) = self.open.take() {
            self.bound[param] = (bindings.split_off(b), key.split_off(k));
        }
    }

    /// Ends the last parameter and appends every parameter's bindings and key in declaration
    /// order.
    fn finish(mut self, bindings: &mut Vec<(Sym, Value, TypeId)>, key: &mut Vec<Value>) {
        self.close(bindings, key);

        for (b, k) in self.bound {
            bindings.extend(b);
            key.extend(k);
        }
    }
}

/// The order a polymorphic struct's parameters are bound in: declaration order, except that a
/// parameter whose type names a later parameter comes after the parameters it may name.
fn binding_order(lit: &ast::StructLit) -> Vec<usize> {
    let names_later = |i: usize| {
        let Some(ty) = &lit.params[i].ty else {
            return false;
        };
        let later: Vec<Sym> = lit.params[i + 1..]
            .iter()
            .filter_map(|p| p.name.map(|n| n.name))
            .collect();
        let mut found = false;

        ast::walk::walk_node(
            ast::walk::Node::Expr(ty),
            &mut Vec::new(),
            &mut |node, _| {
                if let Some(ast::Expr {
                    kind: ast::ExprKind::Ident(name),
                    ..
                }) = node.expr()
                {
                    found |= later.contains(name);
                }

                !found
            },
        );
        found
    };
    let (deferred, plain): (Vec<usize>, Vec<usize>) =
        (0..lit.params.len()).partition(|&i| names_later(i));

    plain.into_iter().chain(deferred).collect()
}

impl TypeState {
    /// The `Type` value standing for a polymorphic struct that has no arguments yet.
    pub fn poly_struct_type(&mut self, ps: PolyStructId) -> TypeId {
        let name = self.poly_structs[ps.0 as usize].name;

        self.types.intern(TypeKind::PolyStruct {
            id: ps,
            name,
        })
    }

    /// Registers the polymorphic struct `lit`, named `name` and declared in `scope`, and returns its id.
    pub fn new_poly_struct(
        &mut self,
        name: Sym,
        lit: Arc<ast::StructLit>,
        scope: ScopeId,
    ) -> PolyStructId {
        self.poly_structs.push(PolyStruct {
            name,
            lit,
            scope,
            instances: HashMap::default(),
            baked: Vec::new(),
            origin: None,
        });
        PolyStructId(self.poly_structs.len() as u32 - 1)
    }

    /// A bare generic name denotes its default instance when every parameter has a default.
    /// Keep the source type available separately for generic patterns and reflection.
    pub(in crate::sema) fn poly_struct_has_defaults(&self, ps: PolyStructId) -> bool {
        self.poly_structs[ps.0 as usize]
            .lit
            .params
            .iter()
            .all(|p| p.default.is_some())
    }
}

/// The error for the argument named `argument` that polymorphic struct `name` has no parameter
/// for, naming the parameters it has.
fn no_such_parameter(name: Sym, argument: Sym, lit: &ast::StructLit, span: Span) -> Diagnostic {
    let names: Vec<String> = lit
        .params
        .iter()
        .filter_map(|p| p.name.map(|i| format!("`{}`", i.name)))
        .collect();

    Diagnostic::new(
        Code::StructNoParameter,
        span,
        format!("`{name}` has no parameter `{argument}`"),
    )
    .with_help(format!("its parameters are {}", names.join(", ")))
}
