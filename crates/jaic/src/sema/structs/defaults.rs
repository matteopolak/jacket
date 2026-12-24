//! Default initializers and constant values of types.
use super::literals::{image_of, write_agg, write_first_agg};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::ide::Owner;
use crate::ir::Ty;
use crate::sema::convert::Site;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::value::Aggregate;
use crate::sema::{
    Arc, Compiler, FileId, Result, ScopeId, Span, TypeId, Value, ast, err, err_help, ir,
};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// Constant image of a default-initialized value (`None` = all zero).
    pub fn default_initializer(
        &mut self,
        ty: TypeId,
        span: Span,
    ) -> Result<Option<Arc<Aggregate>>> {
        if let Some(img) = self.ty.default_images.get(&ty) {
            return Ok(img.clone());
        }

        // The image is cached for every user of the type, so what evaluating the defaults
        // records belongs to the struct, not to whichever body asked first.
        let TypeKind::Struct(s) = *self.ty.types.kind(ty) else {
            return self.default_image(ty, span);
        };

        if !self.defaults_building.insert(ty) {
            let name = self.ty.types.name(ty);

            return err_help(
                Code::CyclicCompileTime,
                span,
                format!("a default value of `{name}` needs the default value of `{name}`"),
                format!("write the value out instead of taking it from a `{name}`"),
            );
        }

        let frame = self.ide_enter(Owner::Layout(s));
        let image = self.default_image(ty, span);

        self.ide_leave(frame);
        self.defaults_building.remove(&ty);

        if self.initializers_waiting.remove(&ty) {
            let func = self.ty.initializers[&ty];
            let built = match &image {
                Ok(_) => self.build_initializer(ty, func, span),
                Err(_) => Ok(()),
            };

            // As in `initializer_proc`: no procedure without a body stays registered.
            if image.is_err() || built.is_err() {
                self.forget_initializer(ty, func);
            }

            built?;
        }

        image
    }

    /// The part of `default_initializer` that runs once per type.
    fn default_image(&mut self, ty: TypeId, span: Span) -> Result<Option<Arc<Aggregate>>> {
        let img = match self.ty.types.kind(ty).clone() {
            TypeKind::Type => {
                // A Type value is a descriptor address. Its default is the
                // canonical void descriptor, not a null pointer image.
                let mut image = Aggregate::zeroed(self.size_of(ty, span)?, span)?;

                self.write_value(&mut image, 0, &Value::Type(TypeId::VOID), ty, span)?;
                Some(Arc::new(image))
            }
            TypeKind::Struct(s) => {
                self.layout_struct(s, span)?;
                let size = self.ty.types.struct_info(s).size;
                let fields = self.ty.types.struct_info(s).fields.clone();
                let inits = self.ty.struct_asts[&s].inits.clone();
                // Built on the first nonzero default: a struct whose defaults are all zero
                // (however large) never gets an image.
                let mut image: Option<Aggregate> = None;

                for (field, (init, scope)) in fields.iter().zip(inits) {
                    match init {
                        Some(e) if matches!(e.kind, E::Uninit) => {}
                        Some(e) => {
                            let value = self.const_value_of_type(scope, &e, field.ty)?;
                            let agg = image_of(&mut image, size, span)?;

                            self.write_value(agg, field.offset, &value, field.ty, e.span)?;
                        }
                        None => {
                            if let Some(inner) = self.default_initializer(field.ty, span)? {
                                write_agg(image_of(&mut image, size, span)?, field.offset, &inner);
                            }
                        }
                    }
                }

                // Field collection already selected #if branches and expanded #insert once.
                for (stmt, scope) in self.ty.struct_asts[&s].overrides.clone() {
                    let ast::StmtKind::Assign {
                        op,
                        lhs,
                        rhs,
                    } = &stmt.kind
                    else {
                        unreachable!("only assignments are retained as defaults");
                    };

                    if *op != ast::AssignOp::Assign {
                        return err(
                            Code::AssignTargetInvalid,
                            stmt.span,
                            "a struct default requires a plain assignment",
                        );
                    }

                    if rhs.len() != 1 && rhs.len() != lhs.len() {
                        return err(
                            Code::NamesButValues,
                            stmt.span,
                            format!("{} names but {} values", lhs.len(), rhs.len()),
                        );
                    }

                    let targets = lhs
                        .iter()
                        .map(|target| self.override_target(ty, scope, target))
                        .collect::<Result<Vec<_>>>()?;
                    let mut values = Vec::new();

                    for (index, value) in rhs.iter().enumerate() {
                        let expected = targets[if rhs.len() == 1 {
                            0
                        } else {
                            index
                        }]
                        .1;
                        let hint = (rhs.len() != 1
                            || targets.len() == 1
                            || crate::sema::calls::is_deferred(value))
                        .then_some(expected);

                        values.extend(
                            self.eval_const_all_expected(scope, value, hint)?
                                .into_iter()
                                .map(|op| (op, value.span)),
                        );
                    }

                    if values.len() != 1 && values.len() != targets.len() {
                        return err(
                            Code::NamesButValues,
                            stmt.span,
                            format!("{} names but {} values", targets.len(), values.len()),
                        );
                    }

                    let mut writes = Vec::new();

                    for (index, (offset, fty)) in targets.into_iter().enumerate() {
                        let (value, at) = &values[if values.len() == 1 {
                            0
                        } else {
                            index
                        }];
                        let value = self.const_value_of_operand(scope, value.clone(), fty, *at)?;

                        writes.push((offset, fty, value, *at));
                    }

                    for (offset, fty, value, at) in writes {
                        self.write_value(
                            image_of(&mut image, size, span)?,
                            offset,
                            &value,
                            fty,
                            at,
                        )?;
                    }
                }

                image.map(Arc::new)
            }
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } => match self.default_initializer(elem, span)? {
                Some(inner) => {
                    let size = self.size_of(elem, span)?;
                    let mut agg = Aggregate::zeroed(size.saturating_mul(n), span)?;

                    for i in 0..n {
                        write_first_agg(&mut agg, i * size, &inner);
                    }

                    Some(Arc::new(agg))
                }
                None => None,
            },
            TypeKind::Distinct(d) => {
                let base = self.ty.types.distincts[d.0 as usize].base;
                self.default_initializer(base, span)?
            }
            _ => None,
        };

        if let Some(image) = &img {
            self.queue_image_bodies(image);
        }

        self.ty.default_images.insert(ty, img.clone());
        Ok(img)
    }

    /// Evaluate a constant expression converted to `ty`.
    pub fn const_value_of_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        ty: TypeId,
    ) -> Result<Value> {
        let op = self.eval_const(scope, expr, Some(ty))?;
        self.const_value_of_operand_at(scope, op, ty, Site::from(expr))
    }

    /// Convert an evaluated constant operand to type `ty` and read its value.
    pub fn const_value_of_operand(
        &mut self,
        scope: ScopeId,
        op: Operand,
        ty: TypeId,
        span: Span,
    ) -> Result<Value> {
        self.const_value_of_operand_at(scope, op, ty, Site::opaque(span))
    }

    fn const_value_of_operand_at(
        &mut self,
        scope: ScopeId,
        op: Operand,
        ty: TypeId,
        at: Site,
    ) -> Result<Value> {
        let span = at.span;
        let file = self.scope_file(scope);
        let mut scratch = FnCtx::new(
            "const".into(),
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

        scratch.compile_time = true;
        scratch.expression_scope = Some(scope);
        scratch.take_context_param(scratch.b.param(0));
        // Lexical callable headers annotate operands, not the constant value
        // stored in a generic binding. Preserve the ordinary conversion first.
        let converted = self.convert(&mut scratch, op, ty, at)?.without_callable();

        match converted {
            Operand::Const {
                value, ..
            } => Ok(value),
            Operand::Type(t) => Ok(Value::Type(t)),
            Operand::Procs(p) if p.len() == 1 => Ok(Value::Proc(p[0])),
            Operand::Void => err(
                Code::ExpressionNoValue,
                span,
                "this expression has no value, so it cannot initialize a variable",
            ),
            other => {
                // Conversions that need code (e.g. boxing into Any) run as a thunk.
                let op = self.run_thunk(scratch, other, span)?.without_callable();

                match op {
                    Operand::Const {
                        value, ..
                    } => Ok(value),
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
        }
    }

    /// Initialize memory at `addr` with the default value of `ty`.
    pub fn init_default(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        addr: ir::Val,
        span: Span,
    ) -> Result<()> {
        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Initialize {
                    place: addr,
                    ty,
                    span,
                },
            );
        }

        let size = self.size_of(ty, span)?;

        match self.default_initializer(ty, span)? {
            None => f.b.zero(addr, size),
            Some(img) => {
                let g = self.default_global_of(ty, &img, size, span)?;
                let src = f.b.global_addr(g);

                f.b.copy(addr, src, size);
            }
        }

        Ok(())
    }

    /// The static copy of the default value of `ty` that variables of it are initialized from,
    /// made on first use; `None` when the default is all zeros.
    pub fn default_global(&mut self, ty: TypeId, span: Span) -> Result<Option<ir::GlobalId>> {
        let size = self.size_of(ty, span)?;

        match self.default_initializer(ty, span)? {
            None => Ok(None),
            Some(img) => self.default_global_of(ty, &img, size, span).map(Some),
        }
    }

    fn default_global_of(
        &mut self,
        ty: TypeId,
        img: &Aggregate,
        size: u64,
        span: Span,
    ) -> Result<ir::GlobalId> {
        if let Some(&g) = self.ty.default_globals.get(&ty) {
            return Ok(g);
        }

        let align = self.align_of(ty, span)?;
        let g = self.out.program.add_global(ir::Global {
            name: format!("default.{}", self.ty.types.name(ty)),
            size,
            align,
            init: img.bytes.clone(),
            relocs: img.relocs.clone(),
            read_only: true,
            export: None,
            section: None,
        });

        self.ty.default_globals.insert(ty, g);
        Ok(g)
    }

    /// The initializer a type description names. The description needs only which procedure it
    /// is, so a body that cannot be built yet (its default runs the procedure being compiled,
    /// which asked for the description) is built at the end of the program.
    pub(in crate::sema) fn described_initializer(
        &mut self,
        ty: TypeId,
        span: Span,
    ) -> Result<ir::FuncId> {
        match self.initializer_proc(ty, span) {
            Ok((func, _)) => Ok(func),
            Err(error) if error.code == Code::CyclicCompileTime => {
                let func = self.reserve_initializer(ty);

                self.initializers_deferred.push(ty);
                Ok(func)
            }
            Err(error) => Err(error),
        }
    }

    /// Builds the body of `function` if it is an initializer that was put off and compile-time
    /// code now calls it. A body that cannot be built at that call either is an error.
    pub(in crate::sema) fn build_initializer_called(
        &mut self,
        function: ir::FuncId,
    ) -> Result<bool> {
        let waiting = self
            .initializers_deferred
            .iter()
            .copied()
            .find(|ty| self.ty.initializers.get(ty) == Some(&function));
        let Some(ty) = waiting else {
            return Ok(false);
        };

        self.build_initializer(ty, function, Span::NONE)?;
        self.initializers_deferred.retain(|&other| other != ty);
        self.drain_bodies()?;
        Ok(true)
    }

    /// Builds what `described_initializer` put off. A body that still fails is an error.
    pub(in crate::sema) fn build_deferred_initializers(&mut self) -> Result<()> {
        while let Some(&ty) = self.initializers_deferred.last() {
            let func = self.ty.initializers[&ty];

            self.build_initializer(ty, func, Span::NONE)?;
            self.initializers_deferred.retain(|&waiting| waiting != ty);
            self.drain_bodies()?;
        }

        Ok(())
    }

    /// `initializer_of(T)`: a `(*void) #no_context` procedure that default-initializes.
    pub fn initializer_proc(&mut self, ty: TypeId, span: Span) -> Result<(ir::FuncId, TypeId)> {
        let proc_ty = self
            .ty
            .types
            .intern(TypeKind::Proc(Arc::new(crate::types::ProcType {
                params: vec![TypeId::VOID_PTR],
                returns: Vec::new(),
                variadic: None,
                c_varargs: false,
                c_call: false,
                no_context: true,
                non_pod_return: false,
                cpp_method: false,
            })));

        if let Some(&func) = self.ty.initializers.get(&ty) {
            return Ok((func, proc_ty));
        }

        let func = self.reserve_initializer(ty);

        // A default may hold the type itself (`base.type = T;`), whose type info names this
        // procedure. Naming it needs no body, and the body needs the default being built.
        if self.defaults_building.contains(&ty) {
            self.initializers_waiting.insert(ty);
        } else if let Err(error) = self.build_initializer(ty, func, span) {
            // A later request must report it too, not get a procedure that does nothing.
            self.forget_initializer(ty, func);
            return Err(error);
        }

        Ok((func, proc_ty))
    }

    /// Unregisters an initializer whose body could not be built, keeping its procedure for the
    /// next request: code lowered meanwhile may already refer to it.
    fn forget_initializer(&mut self, ty: TypeId, func: ir::FuncId) {
        self.ty.initializers.remove(&ty);
        self.ty.failed_initializers.insert(ty, func);
    }

    /// Registers the initializer of `ty`, without a body yet.
    fn reserve_initializer(&mut self, ty: TypeId) -> ir::FuncId {
        if let Some(func) = self.ty.failed_initializers.remove(&ty) {
            self.ty.initializers.insert(ty, func);
            return func;
        }

        let name = format!("__init_{}", self.ty.types.name(ty));
        let declared = self
            .ty
            .types
            .declaration(ty)
            .map_or(0, |span| self.span_key("init", span));
        let key = super::super::symbolic::KeyBuilder::new("init")
            .text(&self.ty.types.full_name(ty))
            .number(declared)
            .finish();
        let func = self.out.program.reserve_func(name, key);

        self.ty.initializers.insert(ty, func);
        self.effects_type_func(func);
        func
    }

    fn build_initializer(&mut self, ty: TypeId, func: ir::FuncId, span: Span) -> Result<()> {
        let sig = ir::Sig {
            params: vec![Ty::Ptr],
            returns: vec![],
            conv: ir::Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };
        let name = format!("__init_{}", self.ty.types.name(ty));
        let mut f = FnCtx::new(name, sig, FileId(0));
        let addr = f.b.param(0);

        self.init_default(&mut f, ty, addr, span)?;
        f.b.ret(Vec::new());
        self.out.program.funcs[func.0 as usize] = Some(f.b.finish());
        Ok(())
    }
}
