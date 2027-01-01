//! Resolving global declarations: constants, globals, types, libraries.
use super::code_export::Expression;
use super::exported_variables::exported_variable;
use super::lower::{Operand, Origin};
use super::scope::{Builtin, EntityKind, EntityState, Found, Resolved, ScopeKind};
use super::value::LibraryId;
use super::{
    Arc, Compiler, Diagnostic, EntityId, FileId, Result, ScopeId, Span, Sym, TypeId, Value, ast,
    err, ir, lambda, procs,
};
use crate::diagnostics::{BoolRole, Code, Data};
use crate::ide::{Owner, Recorder};
use crate::lexer::has_big_float32_exponent;
use crate::sema::SECTION_NOTE;
use crate::sema::TypeState;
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
        let target_reads = self.epochs.target_reads;
        let run_reads = self.epochs.run_reads;
        let changed_runs = self.ct.changed_runs;
        let result = self.resolve_entity_with_runtime_dependencies(id);

        if self.epochs.run_made.contains(&id) {
            self.effects_answered();
        } else if self.epochs.run_reads != run_reads {
            self.epochs.run_made.insert(id);
            self.ct.constant_from_changed |= self.ct.changed_runs != changed_runs;
        }

        if self.epochs.target_made.contains(&id) {
            self.epochs.target_reads += 1;
        } else if self.epochs.target_reads != target_reads {
            self.epochs.target_made.insert(id);
        }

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

        self.entity_mut(id).state = EntityState::Resolving;
        self.ed.entity_retrying(id);
        let traps = self.ct.traps;

        self.epochs.resolving_depth += 1;
        let frame = self.ide_enter(Owner::Entity(id));
        let result = self.resolve_entity_inner(id);

        self.ide_leave(frame);

        // A declaration of a file or a module is the one that owns its error; a local of a body
        // is part of the body.
        if let Err(error) = &result
            && matches!(
                self.scope(self.entity(id).scope).kind,
                ScopeKind::Root | ScopeKind::Module | ScopeKind::File
            )
        {
            self.ed.entity_failed(id, error);
        }

        self.epochs.resolving_depth -= 1;

        match &result {
            Ok(r) => {
                self.entity_mut(id).state = EntityState::Done(r.clone());

                if let (
                    Resolved::Const {
                        ty, ..
                    }
                    | Resolved::Global {
                        ty, ..
                    },
                    EntityKind::Decl {
                        decl,
                        index,
                    },
                ) = (r, &self.entity(id).kind)
                {
                    let (scope, key) = (self.entity(id).home, (decl.id, *index));

                    self.note_declaration_type(scope, key, *ty);
                }

                // The value is kept, so what a type probe was the first to ask for is made for the
                // program, unless the probe made the declaration too.
                if self.ed.type_probe
                    && let Resolved::Const {
                        value: Value::Bytes(image),
                        ..
                    } = r
                    && !self.in_probed_expansion(self.entity(id).scope)
                {
                    self.queue_image_bodies(image);
                }

                if !self.ct.parked_asserts.is_empty() {
                    let (home, name) = (self.entity(id).home, self.entity(id).name);

                    self.unpark_layout_asserts(home, name);
                }
            }
            Err(e) if self.ct.traps != traps => {
                self.entity_mut(id).state = EntityState::Failed(e.clone());
            }
            Err(_) => self.entity_mut(id).state = EntityState::Unresolved,
        }

        result
    }

    fn resolve_entity_inner(&mut self, id: EntityId) -> Result<Resolved> {
        let home = self.entity(id).home;

        self.at_instance_depth_of(home, |c| c.resolve_declaration(id))
    }

    fn resolve_declaration(&mut self, id: EntityId) -> Result<Resolved> {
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
                    let ty = self.type_of_value(&value)?;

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
                self.epochs.placeholder_misses += 1;
                crate::sema::err_help(
                    Code::PlaceholderNeverDefined,
                    span,
                    format!("`{name}` is a #placeholder that was never defined"),
                    "define it with a build metaprogram or an `#insert` before the compile ends, or remove the `#placeholder`",
                )
            }
            EntityKind::Import(import) => {
                let waited = self.named_import_used(id);
                let before = self.before_loading(waited);
                let module = self.resolve_import(scope, &import)?;

                self.loaded(&before)?;
                Ok(Resolved::Module(module))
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

                if decl.backtick
                    && matches!(
                        self.scope(scope).kind,
                        ScopeKind::Module | ScopeKind::File | ScopeKind::Root
                    )
                {
                    return crate::sema::err_help(
                        Code::BacktickNames,
                        span,
                        "backtick names are only valid inside macros",
                        "a backtick reaches the caller of a macro: outside a macro, leave it out",
                    );
                }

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
                self.epochs.target_reads += 1;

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
                self.epochs.target_reads += 1;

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
                self.epochs.target_reads += 1;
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

        // `OS`, `BUILD_OS`, `CPU`, `BUILD_CPU` and `ARCHITECTURE` end here.
        self.epochs.target_reads += 1;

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

    /// Returns the type a constant has when it is used with no declared type: integers are `s64`, a float is `float64` unless it is a `float32` bit pattern, a procedure has its procedure type (a void pointer if its signature does not resolve), and aggregates and `void` are `void`.
    pub fn type_of_value(&mut self, value: &Value) -> Result<TypeId> {
        Ok(match value {
            Value::Int(_) => TypeId::S64,
            Value::Float(v) => crate::sema::expr::float_literal_type(v.precision()),
            Value::Bool(_) => TypeId::BOOL,
            Value::String(_) => TypeId::STRING,
            Value::Type(_) => TypeId::TYPE,
            Value::Null => TypeId::NULL,
            Value::Proc(p) => self.proc_type(*p, Span::NONE)?,
            Value::Code(_) => TypeId::CODE,
            Value::Scope(_) => TypeId::SCOPE,
            Value::Bytes(_) | Value::Void => TypeId::VOID,
        })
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
            let mut d = Diagnostic::new(
                Code::TypeMismatch,
                value_span,
                format!(
                    "type mismatch: expected `{}`, found `{}`",
                    self.ty.types.name(declared),
                    self.ty.types.name(ty)
                ),
            );

            if let Some(role) = BoolRole::of(ty == TypeId::BOOL, declared == TypeId::BOOL) {
                d = d.with_data(Data::Bool(role));
            }

            return Err(Box::new(d));
        }

        let from = ty;
        let ty = match expected {
            Some(t) => t,
            None if untyped => {
                let written = match origin {
                    Origin::Unsigned(w) => Some(w),
                    _ => None,
                };
                let entity = self.entity_mut(id);

                entity.untyped_const = true;
                entity.own_type = matches!(origin, Origin::Run | Origin::NamedRun);
                entity.complement = origin.is_complement();
                entity.written = written;
                self.ty.default_untyped(ty, &value)
            }
            None => ty,
        };
        // A constant with no type of its own and none declared is read by whatever uses it.
        let has_type = expected.is_some() || !untyped;
        let value = if self.ty.types.is_float(ty) {
            match value {
                Value::Int(i) => Value::float(i as f64),
                Value::Float(x)
                    if untyped
                        && expected.is_some()
                        && matches!(
                            self.ty.types.kind(self.ty.types.repr(ty)),
                            TypeKind::Float {
                                bits: 32
                            }
                        ) =>
                {
                    self.warn_float32_rounding(x.value(), origin, value_span);
                    Value::float(x.value() as f32 as f64)
                }
                Value::Float(x) if has_type => Value::Float(x.typed()),
                v => v,
            }
        } else if expected.is_some()
            && (self.ty.types.wide_float(ty).is_some()
                || (untyped
                    && matches!(value, Value::Int(_))
                    && self.ty.types.int_info(self.ty.types.repr(ty)).is_some()))
        {
            // These convert as they do for a parameter or a default, which checks the range.
            let given = Operand::Const {
                ty: from,
                value,
                untyped,
                origin,
            };
            let scope = self.entity(id).home;

            self.const_value_of_operand(scope, given, ty, value_span)?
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

                self.check_foreign_not_poly(proc, lit, value.span)?;

                self.pr.procs[proc.0 as usize].decl_notes = decl.notes.to_vec();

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
                let ty = self.poly_shape_alias(scope, header);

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
                // The type's literal holds all its notes, for `type_info` and metaprograms.
                let lit = if decl.notes.is_empty() {
                    lit.clone()
                } else {
                    let notes = super::decl_notes::merged(&lit.notes, &decl.notes);

                    Arc::new(ast::StructLit {
                        notes: notes.into_iter().cloned().collect(),
                        ..(**lit).clone()
                    })
                };

                if !lit.params.is_empty() {
                    return Ok(Resolved::PolyStruct(
                        self.ty.new_poly_struct(name, lit, scope),
                    ));
                }

                self.check_struct_modify(name, &lit)?;
                let ty = self.new_struct_type(name, lit, scope, Vec::new(), None);

                return Ok(Resolved::Const {
                    value: Value::Type(ty),
                    ty: TypeId::TYPE,
                });
            }
            ast::ExprKind::Enum(lit) => {
                let name = if super::opened_enums::is_unnamed(name) {
                    Sym::intern("enum")
                } else {
                    name
                };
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
            Some(t) => {
                let ty = self.eval_type(scope, t)?;

                self.require_value_type(ty, t.span)?;
                Some(ty)
            }
            None => None,
        };
        // The initializer as evaluated to find the type, whose value the global takes, so that
        // `x := f();` runs `f` once.
        let mut evaluated: Option<Operand> = None;
        // Foreign data: `x: T #elsewhere lib;`
        let ty = match (&declared, decl.value.get()) {
            (Some(t), _) => *t,
            (None, Some(v)) => {
                let op = self.eval_const(scope, v, None)?;
                let ty = match &op {
                    Operand::Const {
                        ty,
                        value,
                        untyped: true,
                        ..
                    } => self.ty.declared_untyped(*ty, value),
                    Operand::Type(_) => TypeId::TYPE,
                    // `f := (x: int) -> int { ... };` holds a pointer to that procedure.
                    Operand::Procs(procs) if procs.len() == 1 => self.proc_type(procs[0], span)?,
                    other => other.ty(),
                };

                evaluated = Some(op);
                ty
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
        self.note_global(name, ty, decl);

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
            export: decl
                .names
                .iter()
                .position(|n| n.name == name)
                .and_then(|index| exported_variable(decl, index)),
            section: decl
                .notes
                .iter()
                .find_map(|n| n.string_argument(SECTION_NOTE))
                .map(str::to_string),
        });

        if self.is_default_allocator_file(span.file) {
            self.out.program.scratch_globals.insert(global);
            self.out.allocator_globals.insert(global);
        }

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
            Some(v) => {
                let value = match evaluated {
                    Some(op) => self.const_value_of_operand(scope, op, ty, v.span)?,
                    None => self.const_value_of_type(scope, v, ty)?,
                };

                Some(self.global_image(&value, ty, v.span)?)
            }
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
        if let ast::ExprKind::Ident(name, _) = expr.kind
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

        // A name that is a type declared in a file or module (`HANDLE`, `Vector3`) is read the
        // same way, without checking an expression.
        if let ast::ExprKind::Ident(name, _) = expr.kind
            && !self.ed.is_live()
            && let Some(ty) = self.plain_type_named(scope, name, expr.span)?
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
            } => {
                let ty = *ty;

                self.marks_named(span, &ids);
                Ok(Some(ty))
            }
            EntityKind::Decl {
                ..
            } if !self.out.reads_runtime_storage(id) => {
                self.warn_deprecated_names(&ids, name, span);

                match self.resolve_entity(id)? {
                    Resolved::Const {
                        value: Value::Type(ty),
                        ..
                    } => {
                        self.marks_named(span, &ids);
                        Ok(Some(ty))
                    }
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
            Value::Float(x)
                if x.precision() != crate::lexer::FloatLiteralPrecision::Float64
                    && !has_big_float32_exponent(x.value()) =>
            {
                TypeId::F32
            }
            _ => self.default_untyped(ty, value),
        }
    }

    /// The natural type of an untyped literal.
    pub fn default_untyped(&self, ty: TypeId, value: &Value) -> TypeId {
        match value {
            Value::Float(v) if v.precision() == crate::lexer::FloatLiteralPrecision::Float64 => {
                TypeId::F64
            }
            // A literal is `float64` (`float_literal_type`); a constant that came with a type of
            // its own, such as an element of a baked array, keeps it.
            Value::Float(_) if ty == TypeId::F32 => ty,
            Value::Float(_) => TypeId::F64,
            Value::Int(_) if self.types.is_float(ty) => ty,
            // An integer a `#run` computed stays the type it had until context gives another.
            Value::Int(_) if matches!(self.types.kind(ty), TypeKind::Int { .. }) => ty,
            Value::Int(_) => TypeId::S64,
            _ => ty,
        }
    }
}
