//! Resolving global declarations: constants, globals, types, libraries.
use super::code_export::Expression;
use super::lower::{Operand, Origin};
use super::scope::{Builtin, EntityKind, EntityState, Found, Resolved};
use super::value::LibraryId;
use super::{
    Arc, Compiler, Diagnostic, EntityId, FileId, Result, ScopeId, Span, Sym, TypeId, Value, ast,
    err, ir, lambda, procs,
};
use crate::diagnostics::Code;
use crate::ide::{Owner, Recorder};
use crate::lexer::has_big_float32_exponent;
use crate::sema::SECTION_NOTE;
use crate::sema::TypeState;
use crate::sema::speculative::FirstUse;
use crate::types::{DistinctInfo, TypeKind};

pub struct LibraryInfo {
    pub name: String,
    pub system: bool,
    pub ir: usize,
}


impl Compiler {
    /// Resolve an entity to its value/storage, checking it on first use.
    pub fn resolve_entity(&mut self, id: EntityId) -> Result<Resolved> {
        self.check_not_stopped(self.entity(id).span)?;
        self.out.begin_runtime_storage_dependencies();
        let result = self.resolve_entity_with_runtime_dependencies(id);
        let values = self.out.end_runtime_storage_dependencies()?;

        if result.is_ok() {
            self.finish_runtime_storage_entity(id, &values);
        }

        result
    }

    fn resolve_entity_with_runtime_dependencies(&mut self, id: EntityId) -> Result<Resolved> {
        if let Some(definitions) = self.diag.dependencies.bindings.get(&id).cloned() {
            if definitions.len() == 1 {
                return self.resolve_entity(definitions[0]);
            }

            let mut procedures = Vec::new();

            for definition in definitions {
                match self.resolve_entity(definition)? {
                    Resolved::Proc(procedure)
                    | Resolved::Const {
                        value: Value::Proc(procedure),
                        ..
                    } => procedures.push(procedure),
                    Resolved::ProcSet(set) => procedures.extend(set),
                    _ => {
                        return err(
                            Code::InternalError,
                            self.entity(id).span,
                            "internal compiler error: multiple placeholder definitions must form a procedure overload set",
                        );
                    }
                }
            }

            return Ok(Resolved::ProcSet(procedures));
        }

        match &self.entity(id).state {
            EntityState::Done(r) => return Ok(r.clone()),
            EntityState::Resolving => {
                crate::sema::body_probe::write(crate::sema::body_probe::W::EpochsInProgressMisses);
                self.epochs.in_progress_misses += 1;
                let e = self.entity(id);

                return err(
                    Code::CircularDependency,
                    e.span,
                    format!("circular dependency while resolving `{}`", e.name),
                );
            }
            EntityState::Failed(e) => return Err(e.clone()),
            EntityState::Unresolved => {}
        }

        super::body_probe::bump(super::body_probe::C::EntResolve);
        let globals_before = super::speculative::local_globals_len();

        self.set_entity_state(id, EntityState::Resolving, globals_before);
        let traps = self.ct.traps;

        crate::sema::body_probe::write(crate::sema::body_probe::W::EpochsResolvingDepth);
        self.epochs.resolving_depth += 1;
        let frame = self.ed.enter(Owner::Entity(id));
        let result = self.first_use(FirstUse::Entity(id), |c| c.resolve_entity_inner(id));

        self.ed.leave(frame);

        crate::sema::body_probe::write(crate::sema::body_probe::W::EpochsResolvingDepth);
        self.epochs.resolving_depth -= 1;

        match &result {
            Ok(r) => self.set_entity_state(id, EntityState::Done(r.clone()), globals_before),
            Err(e) if self.ct.traps != traps => {
                self.entity_mut(id).state = EntityState::Failed(e.clone());
            }
            Err(_) => self.set_entity_state(id, EntityState::Unresolved, globals_before),
        }

        result
    }

    fn resolve_entity_inner(&mut self, id: EntityId) -> Result<Resolved> {
        let entity = self.entity(id);
        let (name, span, scope) = (entity.name, entity.span, entity.home);

        match entity.kind.clone() {
            // Not a failure: the value is only known once the struct is instantiated.
            EntityKind::UnboundGenericParameter => Err(Box::new(Diagnostic::new(
                Code::Unknown,
                span,
                format!("generic parameter `{name}` has no concrete binding"),
            ))),
            EntityKind::Const {
                value,
                ty,
            } => {
                if ty == TypeId::VOID {
                    // Module parameter provided by an import: type from its value.
                    let ty = self.type_of_value(&value);

                    return Ok(Resolved::Const {
                        value,
                        ty,
                    });
                }

                Ok(Resolved::Const {
                    value,
                    ty,
                })
            }
            EntityKind::Local {
                ..
            } => err(
                Code::InternalError,
                span,
                format!("internal compiler error: local `{name}` resolved as a declaration"),
            ),
            EntityKind::EnumMember {
                ty,
                initializer,
            } => self.resolve_enum_initializer(scope, ty, &initializer, span),
            EntityKind::Placeholder => {
                // Top-level items that needed it wait for the metaprogram to define it.
                self.diag.dependencies.read_placeholder(id);
                crate::sema::body_probe::write(crate::sema::body_probe::W::EpochsPlaceholderMisses);
                self.epochs.placeholder_misses += 1;
                crate::sema::err_help(
                    Code::PlaceholderNeverDefined,
                    span,
                    format!("`{name}` is a #placeholder that was never defined"),
                    "define it with a build metaprogram or an `#insert` before the compile ends, or remove the `#placeholder`",
                )
            }
            EntityKind::Import(import) => {
                Ok(Resolved::Module(self.resolve_import(scope, &import)?))
            }
            EntityKind::Builtin(Builtin::Type(t)) => Ok(Resolved::Const {
                value: Value::Type(t),
                ty: TypeId::TYPE,
            }),
            // Name lookup in checked code turns these into `Operand::Builtin` and never resolves
            // them; the IDE queries (signature help, member receivers) resolve whatever a name
            // finds, so a builtin proc is an answer they skip, not an invariant violation.
            EntityKind::Builtin(Builtin::Proc(_)) => err(
                Code::InternalError,
                span,
                format!(
                    "internal compiler error: `{name}` is a builtin procedure without a declaration"
                ),
            ),
            EntityKind::Builtin(Builtin::TargetConstant(sym)) => self.target_constant(sym, span),
            EntityKind::Decl {
                decl,
                index,
            } => {
                self.parse_decl_value(scope, &decl)?;

                match decl.kind {
                    ast::DeclKind::Const => self.resolve_const_decl(id, scope, name, &decl, index),
                    ast::DeclKind::Var => self.resolve_global_var(scope, name, &decl),
                }
            }
        }
    }

    fn target_constant(&mut self, sym: Sym, span: Span) -> Result<Resolved> {
        let (host_os, host_cpu) = (
            self.options.host_platform().os,
            self.options.host_platform().cpu,
        );
        let (enum_name, member) = match sym.as_str() {
            "OS" => (
                "Operating_System_Tag",
                crate::target::os_member(self.options.os()),
            ),
            "BUILD_OS" => ("Operating_System_Tag", crate::target::os_member(host_os)),
            "CPU" => ("CPU_Tag", crate::target::cpu_member(self.options.cpu())),
            "BUILD_CPU" => ("CPU_Tag", crate::target::cpu_member(host_cpu)),
            "ARCHITECTURE" => (
                "Architecture",
                crate::target::architecture_member(
                    self.options.cpu(),
                    self.options.layout().ptr_bytes() as u32,
                ),
            ),
            "IS_CROSS_COMPILING" => {
                return Ok(Resolved::Const {
                    value: Value::Bool(
                        (self.options.os(), self.options.cpu()) != (host_os, host_cpu),
                    ),
                    ty: TypeId::BOOL,
                });
            }
            // Every context carries `stack_trace`, so per-thread state sized by this constant
            // exists whether or not a build later turns the traces off.
            "_STACK_TRACE" => {
                return Ok(Resolved::Const {
                    value: Value::Bool(true),
                    ty: TypeId::BOOL,
                });
            }
            // Whether this build records which lines run (`-coverage`): the test runner then
            // tells the coverage runtime where each test starts.
            "_JAIC_COVERAGE" => {
                return Ok(Resolved::Const {
                    value: Value::Bool(crate::knobs::get().coverage.is_some()),
                    ty: TypeId::BOOL,
                });
            }
            "MACHINE_OPTIONS_SIZE" => {
                return Ok(Resolved::Const {
                    value: Value::Int(super::MACHINE_OPTIONS_SIZE as i128),
                    ty: TypeId::S64,
                });
            }
            "TEMPORARY_STORAGE_SIZE" => {
                self.out
                    .note_runtime_storage_dependencies(&[self.options.temporary_storage_size()]);
                return Ok(Resolved::Const {
                    value: Value::Int(self.options.temporary_storage_size() as i128),
                    ty: TypeId::S64,
                });
            }
            "LANGUAGE_VERSION_MAJOR" => {
                return Ok(Resolved::Const {
                    value: Value::Int(crate::build::LANGUAGE_VERSION.0.into()),
                    ty: TypeId::S64,
                });
            }
            "LANGUAGE_VERSION_MINOR" => {
                return Ok(Resolved::Const {
                    value: Value::Int(crate::build::LANGUAGE_VERSION.1.into()),
                    ty: TypeId::S64,
                });
            }
            _ => unreachable!(),
        };
        let Some(preload) = self.ns.preload else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("`{sym}` requires Preload"),
            );
        };
        let ids = self.module_declarations(preload, Sym::intern(enum_name))?;
        let Some(&enum_entity) = ids.first() else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("Preload does not define {enum_name}"),
            );
        };
        let Resolved::Const {
            value: Value::Type(ty),
            ..
        } = self.resolve_entity(enum_entity)?
        else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("{enum_name} is not a type"),
            );
        };
        let TypeKind::Enum(e) = self.ty.types.kind(ty).clone() else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("{enum_name} is not an enum"),
            );
        };
        let info = self.ty.types.enum_info(e);
        let Some(&(_, value)) = info.members.iter().find(|(n, _)| n.as_str() == member) else {
            return err(
                Code::PreloadMissingDeclaration,
                span,
                format!("{enum_name} has no member {member}"),
            );
        };

        Ok(Resolved::Const {
            value: Value::Int(value),
            ty,
        })
    }

    /// Returns the type a constant has when it is used with no declared type: integers are `s64`, a float is `float32` unless it requires or defaults to `float64`, a procedure has its procedure type (a void pointer if its signature does not resolve), and aggregates and `void` are `void`.
    pub fn type_of_value(&mut self, value: &Value) -> TypeId {
        match value {
            Value::Int(_) => TypeId::S64,
            Value::Float(_, p) => {
                if p.defaults_to_float64 || p.requires_float64 {
                    TypeId::F64
                } else {
                    TypeId::F32
                }
            }
            Value::Bool(_) => TypeId::BOOL,
            Value::String(_) => TypeId::STRING,
            Value::Type(_) => TypeId::TYPE,
            Value::Null => TypeId::NULL,
            // A procedure whose signature does not resolve reports that where it is used; as a
            // bare value it is only an address.
            Value::Proc(p) => self.proc_type(*p, Span::NONE).unwrap_or(TypeId::VOID_PTR),
            Value::Code(_) => TypeId::CODE,
            Value::Scope(_) => TypeId::SCOPE,
            Value::Bytes(_) | Value::Void => TypeId::VOID,
        }
    }

    /// The constant a declaration's evaluated value gives: checked against the declared type
    /// `expected`, and converted to it.
    fn finish_const_decl(
        &mut self,
        id: EntityId,
        expected: Option<TypeId>,
        value_span: Span,
        (ty, value, untyped, origin): (TypeId, Value, bool, Origin),
    ) -> Result<Resolved> {
        // A typed value must convert to the declared type: `M : s32 : "wide";` is a mismatch.
        // A string literal is also the C string of its bytes (`NAME : *u8 : "text";`).
        let c_string = matches!(value, Value::String(_))
            && self.ty.types.pointee(expected.unwrap_or(TypeId::VOID)) == Some(TypeId::U8);

        if let Some(declared) = expected
            && !untyped
            && !c_string
            && ty != declared
            && self.implicit_cost(ty, false, declared).is_none()
        {
            return err(
                Code::TypeMismatch,
                value_span,
                format!(
                    "type mismatch: expected `{}`, found `{}`",
                    self.ty.types.name(declared),
                    self.ty.types.name(ty)
                ),
            );
        }

        let ty = match expected {
            Some(t) => t,
            None if untyped => {
                self.entity_mut(id).untyped_const = true;
                self.ty.default_untyped(ty, &value)
            }
            None => ty,
        };
        let value = if self.ty.types.is_float(ty) {
            match value {
                Value::Int(i) => Value::float(i as f64),
                Value::Float(x, _)
                    if untyped
                        && expected.is_some()
                        && matches!(
                            self.ty.types.kind(self.ty.types.repr(ty)),
                            TypeKind::Float {
                                bits: 32
                            }
                        ) =>
                {
                    self.warn_float32_rounding(x, origin, value_span);
                    Value::float(x as f32 as f64)
                }
                v => v,
            }
        } else if let Value::Int(i) = value
            && untyped
            && expected.is_some()
            && let Some((bits, signed)) = self.ty.types.int_info(self.ty.types.repr(ty))
            && signed
            && bits <= 64
            && crate::sema::convert::int_fits(i, bits, signed)
        {
            // A bit pattern that fills a signed type (`0x8000_0000` for `s32`) is the
            // negative number its sign bit makes.
            Value::Int(crate::int_arith::wrap(i, bits, signed))
        } else {
            value
        };

        Ok(Resolved::Const {
            value,
            ty,
        })
    }

    fn resolve_const_decl(
        &mut self,
        id: EntityId,
        scope: ScopeId,
        name: Sym,
        decl: &Arc<ast::Decl>,
        index: usize,
    ) -> Result<Resolved> {
        let Some(value) = decl.value.get() else {
            return err(
                Code::InternalError,
                decl.span,
                "internal compiler error: constant declaration without a value",
            );
        };
        // `a, b :: 1, 2;` gives each name its own value.
        let listed = 1 + decl.extra_values().len();
        let value = match index {
            _ if listed == 1 => value,
            _ if listed != decl.names.len() => {
                let written: Vec<&ast::Expr> =
                    std::iter::once(value).chain(decl.extra_values()).collect();

                return Err(self.count_mismatch(
                    decl.span,
                    (decl.names.len(), "names"),
                    listed,
                    &written,
                ));
            }
            0 => value,
            i => &decl.extra_values()[i - 1],
        };
        let multiple = decl.names.len() > 1 && listed == 1;

        match &value.kind {
            // `a, b :: #run f();` takes one value each (below).
            _ if multiple => {}
            ast::ExprKind::Proc(lit) => {
                let proc = self.new_source_proc(name, lit.clone(), scope, value.span);

                if !decl.notes.is_empty() {
                    self.pr.proc_decl_notes.insert(proc, decl.notes.to_vec());
                }

                return Ok(Resolved::Proc(proc));
            }
            ast::ExprKind::Lambda {
                header,
                body,
            } => {
                let lit = lambda::lambda_lit(header, body);

                return Ok(Resolved::Proc(
                    self.new_source_proc(name, lit, scope, value.span),
                ));
            }
            // `Iter :: #type (value: *$T, body: Code);` names a shape: `$` stands for the variable.
            ast::ExprKind::TypeDirective {
                modifier: ast::TypeModifier::Plain,
                ty: inner,
                ..
            } if matches!(inner.kind, ast::ExprKind::ProcType(_)) && procs::has_poly(inner) => {
                let ast::ExprKind::ProcType(header) = &inner.kind else {
                    return err(
                        Code::InternalError,
                        value.span,
                        "internal compiler error: a procedure type shape is not a procedure type",
                    );
                };
                let ty = self.poly_header_type(scope, header);

                self.ty.poly_aliases.insert(ty);

                return Ok(Resolved::Const {
                    value: Value::Type(ty),
                    ty: TypeId::TYPE,
                });
            }
            ast::ExprKind::ProcType(header)
                if header
                    .flags
                    .other
                    .iter()
                    .any(|f| f.name.as_str() == "entry_point") =>
            {
                let lit = Arc::new(ast::ProcLit::new(header.clone(), None));

                return Ok(Resolved::Proc(
                    self.new_source_proc(name, lit, scope, value.span),
                ));
            }
            ast::ExprKind::Struct(lit) => {
                if !lit.params.is_empty() {
                    return Ok(Resolved::PolyStruct(self.ty.new_poly_struct(
                        name,
                        lit.clone(),
                        scope,
                    )));
                }

                self.check_struct_modify(name, lit)?;
                let ty = self.new_struct_type(name, lit.clone(), scope, Vec::new(), None);

                return Ok(Resolved::Const {
                    value: Value::Type(ty),
                    ty: TypeId::TYPE,
                });
            }
            ast::ExprKind::Enum(lit) => {
                let ty = self.new_enum_type(name, lit, scope)?;

                return Ok(Resolved::Const {
                    value: Value::Type(ty),
                    ty: TypeId::TYPE,
                });
            }
            ast::ExprKind::TypeDirective {
                modifier,
                ty,
                from,
            } if *modifier != ast::TypeModifier::Plain || !from.is_empty() => {
                let (base, from) = self.eval_distinct(scope, *modifier, ty, from)?;
                let ty = self.ty.types.new_distinct(DistinctInfo {
                    name,
                    base,
                    isa: *modifier == ast::TypeModifier::Isa,
                    from,
                });

                self.ty.nominal_origins.insert(ty, (value.span, scope));

                return Ok(Resolved::Const {
                    value: Value::Type(ty),
                    ty: TypeId::TYPE,
                });
            }
            ast::ExprKind::UnknownDirective(boxed) => {
                let crate::ast::UnknownDirective {
                    kind,
                    flags,
                    operand,
                    ..
                } = &**boxed;

                if let crate::ast::DirectiveKind::Library {
                    system,
                } = *kind
                {
                    let id =
                        self.declare_library(scope, system, flags, operand.as_ref(), value.span)?;
                    return Ok(Resolved::Library(id));
                }
            }
            _ => {}
        }

        let expected = match &decl.ty {
            Some(t) => Some(self.eval_type(scope, t)?),
            None => None,
        };
        let op = if multiple {
            // Evaluated once for all the names.
            // Per scope: a macro body's declaration is evaluated per expansion.
            let values = if let Some(values) = self.pr.multi_consts.get(&(decl.id, scope)) {
                values.clone()
            } else {
                let values = self.eval_const_all(scope, value)?;

                self.pr
                    .multi_consts
                    .insert((decl.id, scope), values.clone());
                values
            };

            match values.get(index) {
                Some(op) => op.clone(),
                None => {
                    return Err(self.count_mismatch(
                        decl.span,
                        (decl.names.len(), "names"),
                        values.len(),
                        &[],
                    ));
                }
            }
        } else {
            let what = "constant declaration needs a constant value";
            self.eval_const_as(scope, value, expected, Some(what))?
        };
        let value_span = value.span;

        match op.without_callable() {
            Operand::Type(t) => Ok(Resolved::Const {
                value: Value::Type(t),
                ty: TypeId::TYPE,
            }),
            Operand::Const {
                ty,
                value,
                untyped,
                origin,
            } => self.finish_const_decl(id, expected, value_span, (ty, value, untyped, origin)),
            Operand::Procs(procs) if procs.len() == 1 => Ok(Resolved::Proc(procs[0])),
            Operand::Procs(procs) => Ok(Resolved::ProcSet(procs)),
            Operand::Module(m) => Ok(Resolved::Module(m)),
            Operand::PolyStruct(p) => Ok(Resolved::PolyStruct(p)),
            Operand::Library(l) => Ok(Resolved::Library(l)),
            Operand::Void if matches!(value.kind, ast::ExprKind::Run { .. }) => err(
                Code::RunReturns,
                value.span,
                "this #run returns no value, so it cannot be a constant's value; to only run it at compile time, write the #run as a statement",
            ),
            Operand::Void => err(
                Code::ExpressionNoValue,
                value.span,
                "this expression has no value, so it cannot be a constant's value",
            ),
            _ => err(
                Code::InternalError,
                value.span,
                "internal compiler error: a constant declaration reached a value that is neither constant nor an error",
            ),
        }
    }

    /// Returns the file that `scope` is written in, found through its parents. Returns `FileId(0)` if none has one.
    pub fn scope_file(&self, mut scope: ScopeId) -> FileId {
        loop {
            let s = self.scope(scope);

            if let Some(f) = s.file {
                return f;
            }

            match s.parent {
                Some(p) => scope = p,
                None => return FileId(0),
            }
        }
    }

    fn resolve_global_var(
        &mut self,
        scope: ScopeId,
        name: Sym,
        decl: &Arc<ast::Decl>,
    ) -> Result<Resolved> {
        let span = decl.span;
        let declared = match &decl.ty {
            Some(t) => Some(self.eval_type(scope, t)?),
            None => None,
        };
        // A typed result of evaluating the initializer to find the type; reused so that
        // `x := #run f();` runs `f` once.
        let mut evaluated: Option<Value> = None;
        // Foreign data: `x: T #elsewhere lib;`
        let ty = match (&declared, decl.value.get()) {
            (Some(t), _) => *t,
            (None, Some(v)) => {
                let op = self.eval_const_or_run(scope, v, None)?;

                match &op {
                    Operand::Const {
                        ty,
                        value,
                        untyped,
                        ..
                    } => {
                        if *untyped {
                            self.ty.declared_untyped(*ty, value)
                        } else {
                            evaluated = Some(value.clone());
                            *ty
                        }
                    }
                    Operand::Type(_) => TypeId::TYPE,
                    // `f := (x: int) -> int { ... };` holds a pointer to that procedure.
                    Operand::Procs(procs) if procs.len() == 1 => self.proc_type(procs[0], span)?,
                    other => other.ty(),
                }
            }
            (None, None) => {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: global declaration without a type or a value",
                );
            }
        };

        self.ensure_storage_type(ty, span)?;

        if let Some(foreign) = &decl.foreign() {
            return self.foreign_global(scope, name, foreign, ty, span);
        }

        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let mut align = align;

        if let Some(a) = &decl.align() {
            let a = self.eval_int(scope, a)?;

            align = align.max(a as u64);
        }

        let global = self.out.program.add_global(ir::Global {
            name: name.to_string(),
            size,
            align,
            init: Vec::new(),
            relocs: Vec::new(),
            read_only: false,
            export: None,
            section: decl
                .notes
                .iter()
                .find_map(|n| n.string_argument(SECTION_NOTE))
                .map(str::to_string),
        });

        self.debug_global(global, name, ty, span);

        if self.meta.twin {
            self.out.declared_globals.insert(global, (name, span));
        }

        if decl.flags().iter().any(|f| f.name.as_str() == "no_reset") {
            self.out.no_reset_globals.push((global, ty));
        } else {
            self.out.program.reset_globals.push(global);
        }

        // Mark resolved before evaluating the initializer so self-references work.
        // The entity state is set by resolve_entity on return; initializers that
        // reference this global's address see it through `pending_globals`.
        let init = match decl.value.get() {
            Some(v) if matches!(v.kind, ast::ExprKind::Uninit) => None,
            Some(_) if evaluated.is_some() => {
                let size = self.size_of(ty, span)?;
                let mut agg = super::value::Aggregate::zeroed(size, span)?;

                self.write_value(&mut agg, 0, evaluated.as_ref().unwrap(), ty, span)?;
                Some(Arc::new(agg))
            }
            Some(v) => Some(self.global_initializer(scope, v, ty)?),
            None => self.default_initializer(ty, span)?,
        };

        if let Some(agg) = init {
            let g = &mut self.out.program.globals[global.0 as usize];

            g.init.clone_from(&agg.bytes);
            g.relocs.clone_from(&agg.relocs);
        }

        Ok(Resolved::Global {
            storage: ir::Storage::Data(global),
            ty,
        })
    }

    /// `x: T #elsewhere lib ["symbol"];`: a variable defined by a foreign
    /// library (or the process). `__runtime_info` without a library is the
    /// compiler's own runtime information, and `__jaic_build_directory` the
    /// directory the build started in (`build_directory_global`).
    fn foreign_global(
        &mut self,
        scope: ScopeId,
        name: Sym,
        foreign: &ast::Foreign,
        ty: TypeId,
        span: Span,
    ) -> Result<Resolved> {
        if foreign.library.is_none() && name.as_str() == super::private_names::BUILD_DIRECTORY {
            let global = self.build_directory_global();

            return Ok(Resolved::Global {
                storage: ir::Storage::Data(global),
                ty,
            });
        }

        if foreign.library.is_none() && name.as_str() == super::runtime_info::RUNTIME_INFO {
            let global = self.runtime_info_global(span)?;

            return Ok(Resolved::Global {
                storage: ir::Storage::Data(global),
                ty,
            });
        }

        let library = match &foreign.library {
            Some(lib) => self.resolve_library(scope, lib)?,
            None => None,
        };
        let symbol = match &foreign.name {
            ast::ForeignName::Named(s) => s.to_string(),
            ast::ForeignName::Default => name.to_string(),
        };
        let foreign = self.out.program.add_foreign(ir::Foreign {
            symbol,
            library,
            sig: ir::Sig {
                params: Vec::new(),
                returns: Vec::new(),
                conv: ir::Conv::C,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
            is_data: true,
        });

        Ok(Resolved::Global {
            storage: ir::Storage::Foreign(foreign),
            ty,
        })
    }

    /// Evaluate a type expression.
    pub fn eval_type(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<TypeId> {
        if let ast::ExprKind::Ident(name) = expr.kind
            && let Some(ty) = self.builtin_type_named(scope, name)?
        {
            self.record_expression_type_in(
                Expression::constant_in(scope),
                expr.span,
                TypeId::TYPE,
                false,
            );

            return Ok(ty);
        }

        let op = self.eval_const(scope, expr, Some(TypeId::TYPE))?;
        self.operand_as_type(op, expr.span)
    }

    /// The type a plain name means when it is a builtin type name (`s32`, `u8`, `string`) that
    /// no declaration nearer than the root scope hides, so a field's type is read without the
    /// thunk, scope and operand that checking an expression builds. Anything else, and every
    /// compile with an editor attached, is checked as an expression. The type is recorded for
    /// typed code export as checking the expression records it.
    fn builtin_type_named(&mut self, scope: ScopeId, name: Sym) -> Result<Option<TypeId>> {
        if self.ed.is_live() {
            return Ok(None);
        }

        let Found::Entities(ids) = self.lookup_full(scope, name)? else {
            return Ok(None);
        };

        Ok(match ids[..] {
            [id] => {
                let entity = self.entity(id);

                match entity.kind {
                    EntityKind::Const {
                        value: Value::Type(ty),
                        ..
                    } if entity.scope == self.ns.root_scope => Some(ty),
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// [`Self::builtin_type_named`], and also the type a struct, enum or union written at the
    /// top of a file or module is, once resolved. The caller has checked that nothing watches
    /// the expression. The use of a deprecated name is still reported.
    pub(in crate::sema) fn plain_type_named(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<TypeId>> {
        let Found::Entities(ids) = self.lookup_full(scope, name)? else {
            return Ok(None);
        };
        let [id] = ids[..] else {
            return Ok(None);
        };

        match &self.entity(id).kind {
            EntityKind::Const {
                value: Value::Type(ty),
                ..
            } => Ok(Some(*ty)),
            EntityKind::Decl {
                ..
            } if !self.out.reads_runtime_storage(id) => {
                self.warn_deprecated_names(&ids, name, span);

                match self.resolve_entity(id)? {
                    Resolved::Const {
                        value: Value::Type(ty),
                        ..
                    } => Ok(Some(ty)),
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    /// The base of a `#type` directive declared at `scope` and the types it lists in `#from`.
    fn eval_distinct(
        &mut self,
        scope: ScopeId,
        modifier: ast::TypeModifier,
        base: &ast::Expr,
        from: &[ast::Expr],
    ) -> Result<(TypeId, Vec<TypeId>)> {
        let base = self.eval_type(scope, base)?;
        let from = from
            .iter()
            .map(|t| Ok((self.eval_type(scope, t)?, t.span)))
            .collect::<Result<Vec<_>>>()?;

        Ok((base, self.distinct_from_types(modifier, base, &from)?))
    }

    /// Reads `op` as a type: a type, a procedure (its procedure type), or a polymorphic struct whose parameters all have defaults (instantiated with them). Anything else fails with `ExpectedType`.
    pub fn operand_as_type(&mut self, op: Operand, span: Span) -> Result<TypeId> {
        match op {
            Operand::Type(t) => Ok(t),
            Operand::Const {
                value: Value::Type(t),
                ..
            } => Ok(t),
            Operand::Procs(p) if p.len() == 1 => {
                // A procedure name used as a type means its procedure type (e.g. `#type my_proc`).
                self.proc_type(p[0], span)
            }
            // A polymorphic struct whose parameters all have defaults is a type already.
            Operand::PolyStruct(ps) if self.ty.poly_struct_has_defaults(ps) => {
                self.instantiate_struct(ps, Vec::new(), span)
            }
            other => err(
                Code::ExpectedType,
                span,
                format!("expected a type, found {}", self.describe(&other)),
            ),
        }
    }

    /// Returns a short description of what `op` is, such as `a value of type s32` or `a module`, for error messages.
    pub fn describe(&self, op: &Operand) -> String {
        match op {
            Operand::Callable {
                operand, ..
            } => self.describe(operand),
            Operand::Value {
                ty, ..
            }
            | Operand::Place {
                ty, ..
            } => format!("a value of type {}", self.ty.types.name(*ty)),
            Operand::Const {
                ty,
                value,
                ..
            } => format!(
                "constant {} of type {}",
                value.render(&self.ty.types, true),
                self.ty.types.name(*ty)
            ),
            Operand::Type(t) => format!("type {}", self.ty.types.name(*t)),
            Operand::Procs(_) => "a procedure".into(),
            Operand::PolyStruct(_) => "a polymorphic struct".into(),
            Operand::Module(_) => "a module".into(),
            Operand::Builtin(_) => "a builtin procedure".into(),
            Operand::Library(_) => "a library".into(),
            Operand::Multi(_) => "multiple values".into(),
            Operand::Void => "nothing (void)".into(),
        }
    }

    /// Evaluates `expr` in `scope` as a constant integer; a bool gives 0 or 1. Fails with `ExpectedConstantInteger` for anything else.
    pub fn eval_int(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<i128> {
        match self.eval_const(scope, expr, None)? {
            Operand::Const {
                value: Value::Int(v),
                ..
            } => Ok(v),
            Operand::Const {
                value: Value::Bool(v),
                ..
            } => Ok(v as i128),
            other => crate::sema::err_help(
                Code::ExpectedConstantInteger,
                expr.span,
                format!(
                    "expected a constant integer, found {}",
                    self.describe(&other)
                ),
                "write a number, or an expression the compiler can compute, such as `16`",
            ),
        }
    }

    /// Evaluates `expr` in `scope` as a constant, running `#run` code if needed. Fails with `ExpectedConstant` if it is not one.
    pub fn eval_const_value(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<Value> {
        Ok(self.eval_const_typed(scope, expr)?.0)
    }

    /// Like `eval_const_value`, also giving the constant's type (`VOID` when it has none).
    pub fn eval_const_typed(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<(Value, TypeId)> {
        let (value, ty, _) = self.eval_const_literal(scope, expr)?;
        Ok((value, ty))
    }

    /// `eval_const_typed`, plus whether the value is an untyped literal constant (`3`,
    /// `N` for `N :: 3`), which converts to any numeric type it fits.
    pub fn eval_const_literal(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<(Value, TypeId, bool)> {
        let op = self.eval_const_or_run(scope, expr, None)?;

        match op {
            Operand::Type(t) => Ok((Value::Type(t), TypeId::VOID, false)),
            Operand::Const {
                value,
                ty,
                untyped,
                ..
            } => Ok((value, ty, untyped)),
            Operand::Procs(p) if p.len() == 1 => Ok((Value::Proc(p[0]), TypeId::VOID, false)),
            other => err(
                Code::InternalError,
                expr.span,
                format!(
                    "internal compiler error: expected a constant, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// Evaluates the condition of an `#if` as a compile-time bool. Reading a variable is an error.
    pub fn eval_static_condition(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<bool> {
        self.eval_static_condition_as(scope, expr, Some("#if condition must be a constant"))
    }

    /// `eval_static_condition`, with `what` starting the error for a variable read (`None`
    /// allows variables: a `#assert` executes its condition, so it may read what compile-time
    /// code wrote).
    /// Whether the condition of an `#assert` holds: the layout comparisons bindings write by
    /// the thousand are answered directly (`Self::constant_layout_condition`), the rest are
    /// evaluated as a constant that may read compile-time state.
    pub(in crate::sema) fn eval_assert_condition(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<bool> {
        // `#if #exists` reads this flag while a layout is computed.
        let outer = std::mem::replace(&mut self.epochs.in_static_condition, true);
        let direct = self.constant_layout_condition(scope, expr);

        self.epochs.in_static_condition = outer;

        match direct? {
            Some(holds) => Ok(holds),
            None => self.eval_static_condition_as(scope, expr, None),
        }
    }

    pub fn eval_static_condition_as(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        what: Option<&'static str>,
    ) -> Result<bool> {
        let outer = std::mem::replace(&mut self.epochs.in_static_condition, true);
        let holds = self.static_condition(scope, expr, what);

        self.epochs.in_static_condition = outer;

        if self.ed.is_live()
            && let Ok(holds) = holds
        {
            self.ide_note_condition(expr, holds);
        }

        holds
    }

    fn static_condition(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        what: Option<&'static str>,
    ) -> Result<bool> {
        match self.eval_const_as(scope, expr, Some(TypeId::BOOL), what)? {
            Operand::Const {
                value: Value::Bool(b),
                ..
            } => Ok(b),
            Operand::Const {
                value: Value::Int(i),
                ..
            } => Ok(i != 0),
            // Nonzero is true, as for an integer.
            Operand::Const {
                value: Value::Float(x, _),
                ..
            } => Ok(x != 0.0),
            Operand::Const {
                value: Value::Null,
                ..
            } => Ok(false),
            // `#code,null` is the empty code; any other code holds.
            Operand::Const {
                value: Value::Code(code),
                ..
            } => Ok(!matches!(
                &*self.pr.codes[code.0 as usize],
                ast::CodeBody::Expr(e) if matches!(e.kind, ast::ExprKind::Null)
            )),
            Operand::Const {
                value: Value::Proc(_) | Value::Type(_) | Value::String(_),
                ..
            }
            | Operand::Type(_)
            | Operand::Procs(_) => Ok(true),
            // A pointer-sized constant computed at compile time (e.g. a procedure address).
            Operand::Const {
                value: Value::Bytes(agg),
                ty,
                ..
            } if self.ty.types.is_pointer(ty)
                || matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) =>
            {
                Ok(!agg.relocs.is_empty() || agg.bytes.iter().any(|&b| b != 0))
            }
            other => err(
                Code::ConditionMustCompile,
                expr.span,
                format!(
                    "#if condition must be a compile-time constant, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// Evaluate an expression that must fold to a constant (no runtime code).
    pub fn eval_const(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        self.eval_const_as(
            scope,
            expr,
            expected,
            Some("this must be a constant expression"),
        )
    }

    /// `eval_const`, with `what` starting the error for a variable read (`None` allows
    /// variables, whose values are then read at compile time).
    fn eval_const_as(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
        what: Option<&'static str>,
    ) -> Result<Operand> {
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(ir::FuncOrigin::ConstInit, file);

        f.expression_scope = Some(scope);
        f.constant_only = what;
        // Runtime locals of the enclosing procedure are not visible to constants.
        let scope = self.thunk_scope(scope);
        let op = self.check_expr(&mut f, scope, expr, expected)?;
        let value = match &op {
            Operand::Callable {
                operand, ..
            } => operand.as_ref(),
            other => other,
        };

        match value {
            Operand::Value {
                ..
            }
            | Operand::Place {
                ..
            }
            | Operand::Multi(_) => {
                // Not foldable: run the thunk.
                self.run_thunk(f, op, expr.span)
            }
            _ => Ok(op),
        }
    }

    /// Every value of a constant expression (`a, b :: #run f();`).
    pub(super) fn eval_const_all(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Vec<Operand>> {
        self.eval_const_all_expected(scope, expr, None)
    }

    /// Constant results with contextual typing, e.g. `a, b = .MEMBER` in struct defaults.
    pub(super) fn eval_const_all_expected(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Vec<Operand>> {
        if let ast::ExprKind::Run {
            body,
            flags,
        } = &expr.kind
            && flags.iter().any(|flag| flag.name.as_str() == "host")
            && self.options.is_cross_build()
        {
            return self.check_isolated_host_run_all(body, expr.span);
        }

        if let ast::ExprKind::Run {
            body,
            flags,
        } = &expr.kind
            && let Some(results) = self.run_on_host_twin(scope, body, flags, expr.span)?
        {
            return Ok(results);
        }

        if self.meta.twin
            && let ast::ExprKind::Run {
                body, ..
            } = &expr.kind
        {
            return self.run_once_in_twin(scope, body, expr.span, |c| {
                c.eval_const_values(scope, expr, expected)
            });
        }

        self.eval_const_values(scope, expr, expected)
    }

    /// The values of the constant expression `expr`, running it if it is a `#run`.
    fn eval_const_values(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Vec<Operand>> {
        // `#run f()` keeps all of f's results, not only the first.
        let expr = match &expr.kind {
            ast::ExprKind::Run {
                body, ..
            } => match &**body {
                ast::RunBody::Expr(e) => e,
                ast::RunBody::Block(_) => expr,
            },
            _ => expr,
        };
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(ir::FuncOrigin::ConstInit, file);

        f.expression_scope = Some(scope);
        f.constant_only = Some("constant declaration needs a constant value");
        let scope = self.thunk_scope(scope);
        let op = self.check_expr(&mut f, scope, expr, expected)?;
        let value = match &op {
            Operand::Callable {
                operand, ..
            } => operand.as_ref(),
            other => other,
        };

        match value {
            Operand::Value {
                ..
            }
            | Operand::Place {
                ..
            }
            | Operand::Multi(_) => self.run_thunk_all(f, op, expr.span),
            _ => Ok(vec![op]),
        }
    }

    /// Like `eval_const`, but general expressions are always allowed (global initializers).
    pub fn eval_const_or_run(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        self.eval_const_as(scope, expr, expected, None)
    }
}

/// `#library`, `#system_library` and their foreign variants.
impl Compiler {
    /// Register a library named by a `#library`-family directive, declared in `scope`.
    pub(super) fn declare_library(
        &mut self,
        scope: ScopeId,
        system_directive: bool,
        flags: &[ast::Ident],
        operand: Option<&ast::Expr>,
        span: Span,
    ) -> Result<LibraryId> {
        let Some(operand) = operand else {
            return crate::sema::err_help(
                Code::LibraryDirective,
                span,
                "library directive needs a name",
                "name the library: `lib :: #library \"name\";`",
            );
        };
        let lib_name = match &operand.kind {
            ast::ExprKind::Str(s) => String::from_utf8_lossy(s).into_owned(),
            _ => {
                return crate::sema::err_help(
                    Code::LibraryName,
                    operand.span,
                    "library name must be a string literal",
                    "write the library name as a string: `#library \"name\"`",
                );
            }
        };
        let flag = |f: &str| flags.iter().any(|x| x.name.as_str() == f);
        let system = system_directive || flag("system");
        let link_always = flag("link_always");
        let no_dll = flag("no_dll");
        let base_dir = self.file_dir(self.scope_file(scope)).display().to_string();
        let ir = self.out.program.libraries.len();

        self.out.program.libraries.push(ir::Library {
            name: lib_name.clone(),
            system,
            link_always,
            no_dll,
            base_dir,
        });
        self.ns.libraries.push(LibraryInfo {
            name: lib_name,
            system,
            ir,
        });
        Ok(LibraryId(self.ns.libraries.len() as u32 - 1))
    }
}

impl TypeState {
    /// The type a variable, parameter or member gets from an untyped constant it is declared
    /// with (`x := 1.0;`): `float32` for a float, the natural type of the constant otherwise. A
    /// float that `float32` cannot hold (`1.0e39`, more fractional digits than it keeps) stays
    /// `float64`, as only an explicit cast rounds it. A constant declaration (`X :: 1.0;`) stays
    /// untyped instead.
    pub fn declared_untyped(&self, ty: TypeId, value: &Value) -> TypeId {
        match value {
            Value::Float(x, p) if !p.requires_float64 && !has_big_float32_exponent(*x) => {
                TypeId::F32
            }
            _ => self.default_untyped(ty, value),
        }
    }

    /// The natural type of an untyped literal.
    pub fn default_untyped(&self, ty: TypeId, value: &Value) -> TypeId {
        match value {
            Value::Float(_, p) if p.requires_float64 => TypeId::F64,
            // A literal is `float64` (`float_literal_type`); a constant that came with a type of
            // its own, such as an element of a baked array, keeps it.
            Value::Float(..) if ty == TypeId::F32 => ty,
            Value::Float(..) => TypeId::F64,
            Value::Int(_) if self.types.is_float(ty) => ty,
            // An integer a `#run` computed stays the type it had until context gives another.
            Value::Int(_) if matches!(self.types.kind(ty), TypeKind::Int { .. }) => ty,
            Value::Int(_) => TypeId::S64,
            _ => ty,
        }
    }
}
