//! Index expressions and pointer-index operators.
use crate::diagnostics::Code;
use crate::ir::Ty;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::nodes::Operation;
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ast, err, ir};
use crate::types::{ArrayKind, TypeKind};

/// The element an index expression reaches.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Element {
    ty: TypeId,
    size: u64,
    base: Base,
    /// The index is checked against the count at run time.
    check: bool,
}

/// Where the elements of an indexed value are.
#[derive(Clone, Copy, Debug)]
enum Base {
    /// In the value, a fixed array of this many.
    Fixed(u64),
    /// Behind the data pointer of a view or a resizable array.
    Counted(ArrayKind),
    String,
    /// Where the pointer points.
    Pointer,
}

impl Compiler {
    /// The common type of a binary operation.
    /// `x[i]` through `operator *[]`: the returned pointer is the element's place.
    pub(super) fn try_pointer_index_operator(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &Operand,
        index: &Operand,
        span: Span,
    ) -> Result<Option<Operand>> {
        let written = base.ty();

        if !self.pointer_index_reachable(scope, written)? {
            return Ok(None);
        }

        let base = match base.clone().without_callable() {
            // A pointer stored in a variable denotes the receiver, not the
            // address of the variable containing that pointer.
            operand if self.ty.types.pointee(operand.ty()).is_some() => {
                let (ty, val) = self.rvalue(f, operand, span)?;

                Operand::Value {
                    ty,
                    val,
                }
            }
            Operand::Place {
                ty,
                addr,
            } => Operand::Value {
                ty: self.ty.types.pointer(ty),
                val: addr,
            },
            // A constant or computed struct has no address of its own: a pointer receiver gets
            // a temporary copy, as with any other call that takes `*value`.
            operand
                if matches!(self.ty.types.kind(operand.ty()), TypeKind::Struct(_))
                    && self.has_pointer_receiver(scope, "*[]", operand.ty())? =>
            {
                let (ty, val) = self.address_of(f, operand, span)?;

                Operand::Value {
                    ty: self.ty.types.pointer(ty),
                    val,
                }
            }
            // By-value receivers also accept computed aggregate values. The
            // normal call binder retains their type and conversion rules.
            operand => operand,
        };
        let Some(result) =
            self.try_index_operator_overload(f, scope, "*[]", &base, written, index, span)?
        else {
            return Ok(None);
        };
        let (ty, val) = self.rvalue(f, result, span)?;
        let Some(elem) = self.ty.types.pointee(ty) else {
            return crate::sema::err_help(
                Code::OperatorMustReturn,
                span,
                "operator *[] must return a pointer",
                "declare it to return a pointer to the element: `-> *T`",
            );
        };

        Ok(Some(Operand::Place {
            ty: elem,
            addr: val,
        }))
    }

    /// Is there an `operator *[]` for a base of type `ty`: in scope, or one taking it declared
    /// with its struct (the candidates of `try_index_operator_overload`)?
    fn pointer_index_reachable(&mut self, scope: ScopeId, ty: TypeId) -> Result<bool> {
        if !self.operator_candidates(scope, "*[]")?.is_empty() {
            return Ok(true);
        }

        let target = self.ty.types.pointee(ty).unwrap_or(ty);

        if !matches!(self.ty.types.kind(target), TypeKind::Struct(_)) {
            return Ok(false);
        }

        Ok(!self
            .index_operator_candidates(scope, "*[]", ty, target)?
            .is_empty())
    }

    /// [`Self::pointer_index_reachable`] for the base expression of an indexed assignment target
    /// or address-of, whose type is not known yet. The overloads of the struct's own module are
    /// only looked for when the base names a variable, which costs nothing to check twice.
    pub(super) fn pointer_index_reachable_from(
        &mut self,
        scope: ScopeId,
        base: &ast::Expr,
    ) -> Result<bool> {
        if !self.operator_candidates(scope, "*[]")?.is_empty() {
            return Ok(true);
        }

        if !super::constant_paths::names_variable_path(base) {
            return Ok(false);
        }

        let Ok(probe) = self.check_expr_no_emit(scope, base) else {
            return Ok(false);
        };
        self.pointer_index_reachable(scope, probe.ty())
    }

    /// Does an `operator` named `text` take a pointer to `ty` as its first parameter?
    fn has_pointer_receiver(&mut self, scope: ScopeId, text: &str, ty: TypeId) -> Result<bool> {
        let mut procs = self.operator_candidates(scope, text)?;

        procs.retain(|&p| self.first_param_accepts(p, ty));
        Ok(procs.iter().any(|&p| {
            self.proc(p).lit.header.params.first().is_some_and(|param| {
                matches!(
                    param.ty.as_ref().map(|t| &t.kind),
                    Some(ast::ExprKind::Unary(ast::UnOp::Star, _))
                )
            })
        }))
    }

    /// An assignment target. An indexed target prefers `operator *[]`, so the write goes
    /// through the returned pointer; reads of the same expression keep using `operator []`.
    pub(in crate::sema) fn check_target(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        target: &ast::Expr,
    ) -> Result<Operand> {
        match &target.kind {
            ast::ExprKind::Index(base, index)
                if self.spine_indexes_through_pointer(scope, target)? =>
            {
                // A base that is itself an indexed target (`m[3][0] = 5`) is a place too:
                // reading it through `operator []` would write a copy.
                let base_op = if self.spine_indexes_through_pointer(scope, base)? {
                    self.check_target(f, scope, base)?
                } else {
                    self.check_expr(f, scope, base, None)?
                };
                let index_op = self.check_expr(f, scope, index, Some(TypeId::S64))?;

                if self.pointer_index_reachable_from(scope, base)?
                    && let Some(place) =
                        self.try_pointer_index_operator(f, scope, &base_op, &index_op, target.span)?
                {
                    return Ok(place);
                }

                self.index_operand(f, scope, base_op, index_op, index.span, target.span)
            }
            ast::ExprKind::Member(base, member)
                if self.spine_indexes_through_pointer(scope, base)? =>
            {
                let base_op = self.check_target(f, scope, base)?;
                let live = self.ed.is_live();

                if live {
                    self.ide_note_receiver(member.span, &base_op);
                }

                self.note_member(f, scope, target.id, &base_op, member.name);
                let ty = base_op.ty();
                let result = self.member_access(f, scope, base_op, member.name, member.span);

                if live && result.is_ok() {
                    self.ide_note_member_use(member.span, ty, member.name);
                }

                result
            }
            _ => self.check_place_expr(f, scope, target),
        }
    }

    /// Does the chain of members and indexes that `target` ends in index through
    /// `operator *[]` anywhere? Such a target is written in place from the innermost index out.
    pub(in crate::sema) fn spine_indexes_through_pointer(
        &mut self,
        scope: ScopeId,
        target: &ast::Expr,
    ) -> Result<bool> {
        match &target.kind {
            ast::ExprKind::Index(base, _) => Ok(self.pointer_index_reachable_from(scope, base)?
                || self.spine_indexes_through_pointer(scope, base)?),
            ast::ExprKind::Member(base, ..) => self.spine_indexes_through_pointer(scope, base),
            _ => Ok(false),
        }
    }

    pub(in crate::sema) fn check_place_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        target: &ast::Expr,
    ) -> Result<Operand> {
        // A bare target names a place; it does not read the previous pointer value.
        // Scope this to the exact expression, so indirect/indexed targets still read bases.
        let saved = f.lifetime_nonuses;

        if f.lifetimes.is_some() {
            f.lifetime_nonuses = [Some(target.span), None];
        }

        let result = self.check_expr(f, scope, target, None);

        f.lifetime_nonuses = saved;
        result
    }

    pub(super) fn check_index(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        index: &ast::Expr,
        span: Span,
    ) -> Result<Operand> {
        self.pr.member_base = Some(base.span);
        let base_op = self.check_expr(f, scope, base, None)?;

        // `value[xx x]` on a struct with `operator []`: the cast takes its target from the
        // overload picked for the struct, not from an integer index.
        if matches!(
            index.kind,
            ast::ExprKind::Cast {
                ty: None,
                ..
            }
        ) && let Some(result) = self.auto_cast_index_operator(f, scope, &base_op, index, span)?
        {
            return Ok(result);
        }

        let index_op = self.check_expr(f, scope, index, Some(TypeId::S64))?;
        self.index_operand(f, scope, base_op, index_op, index.span, span)
    }

    fn auto_cast_index_operator(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &Operand,
        index: &ast::Expr,
        span: Span,
    ) -> Result<Option<Operand>> {
        let ty = base.ty();

        if !matches!(
            self.ty.types.kind(self.ty.types.repr_struct(ty)),
            TypeKind::Struct(_)
        ) {
            return Ok(None);
        }

        let mut procs = self.operand_operator_candidates(scope, "[]", &[ty])?;

        procs.retain(|&p| self.first_param_accepts(p, ty));

        if procs.is_empty() {
            return Ok(None);
        }

        let arg = |op: Option<Operand>, expr: Option<ast::Expr>| crate::sema::calls::CallArg {
            name: None,
            spread: false,
            expr,
            op,
            span,
            scope,
            written: None,
            own: crate::sema::calls::OwnType::Unknown,
        };
        let args = vec![
            arg(Some(base.clone()), None),
            arg(None, Some(index.clone())),
        ];

        self.call_operator_procs(f, scope, &procs, args, span)
            .map(Some)
    }

    /// Which element `base[index]` of a base of type `bty` is, and what reaching it takes. A
    /// constant index out of a fixed array's bounds is an error here.
    fn decide_element(
        &mut self,
        f: &FnCtx,
        bty: TypeId,
        (index, index_span): (Option<i128>, Span),
        span: Span,
    ) -> Result<Element> {
        // Views, dynamic arrays and strings start with their count.
        let check = !f.checks_off.no_abc() && !f.type_only;

        if check {
            self.note_check_handler(span)?;
        }

        let (ty, base) = match *self.ty.types.kind(self.ty.types.repr(bty)) {
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(count),
            } => {
                // A constant index into a fixed-size array is checked at compile time.
                if !f.type_only
                    && let Some(i) = index
                    && (i < 0 || i >= i128::from(count))
                {
                    return err(
                        Code::ArrayIndex,
                        index_span,
                        format!(
                            "Subscript is out of array bounds. (The attempted index is {i}, but the highest valid index is {}.)",
                            i128::from(count) - 1
                        ),
                    );
                }

                (elem, Base::Fixed(count))
            }
            TypeKind::Array {
                elem,
                kind,
            } => (elem, Base::Counted(kind)),
            TypeKind::String => (TypeId::U8, Base::String),
            TypeKind::Pointer(elem) => (elem, Base::Pointer),
            _ => {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::CannotIndexValue,
                        span,
                        format!("cannot index a value of type {}", self.ty.types.name(bty)),
                    )
                    .with_help("only arrays, strings and pointers can be indexed"),
                ));
            }
        };

        Ok(Element {
            ty,
            size: self.size_of(ty, span)?,
            base,
            check,
        })
    }

    /// Emit the address of element `idx` of `base`, and return it after the address of the
    /// first element.
    fn lower_element(
        &mut self,
        f: &mut FnCtx,
        base: Operand,
        idx: ir::Val,
        element: Element,
        span: Span,
    ) -> Result<(ir::Val, ir::Val)> {
        let mut checked_fixed_count = None;
        let data = match element.base {
            Base::Fixed(n) => {
                let (_, addr) = self.storage_address(f, base, span)?;

                if element.check {
                    checked_fixed_count = Some(n);
                    let count = f.b.iconst(Ty::I64, n);

                    f.b.intrinsic(ir::Intrinsic::BoundsCheck, vec![idx, count], &[]);
                }

                addr
            }
            Base::Counted(kind) => {
                let (_, addr) = self.storage_address(f, base, span)?;

                if element.check {
                    let count = f.b.load(Ty::I64, addr);

                    f.b.intrinsic(ir::Intrinsic::BoundsCheck, vec![idx, count], &[]);
                }

                let p = self.array_data_at(f, addr, kind);

                f.b.load(Ty::Ptr, p)
            }
            Base::String => {
                let (_, addr) = self.storage_address(f, base, span)?;

                if element.check {
                    let count = f.b.load(Ty::I64, addr);

                    f.b.intrinsic(ir::Intrinsic::BoundsCheck, vec![idx, count], &[]);
                }

                let p = self.view_data_at(f, addr);

                f.b.load(Ty::Ptr, p)
            }
            Base::Pointer => self.rvalue(f, base, span)?.1,
        };
        let size = element.size;
        let s = f.b.iconst(Ty::I64, size);
        let off = f.b.bin(ir::BinOp::Mul, Ty::I64, idx, s);
        let addr = if let Some(bytes) = checked_fixed_count.and_then(|n| n.checked_mul(size)) {
            f.b.checked_array_addr(data, off, bytes, size)
        } else {
            f.b.ptr_add(data, off)
        };

        Ok((data, addr))
    }

    /// `base[index]` on checked operands.
    pub(in crate::sema) fn index_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base_op: Operand,
        index_op: Operand,
        index_span: Span,
        span: Span,
    ) -> Result<Operand> {
        // A field named through its owning type has no instance storage. In
        // type_of, represent its array as a type-only place so indexing finds
        // the element type through the ordinary array rules, without a load.
        let base_op = match base_op {
            Operand::Type(ty)
                if f.type_only
                    && matches!(
                        self.ty.types.kind(self.ty.types.repr(ty)),
                        TypeKind::Array { .. }
                    ) =>
            {
                Operand::Place {
                    ty,
                    addr: f.b.iconst(Ty::Ptr, 0),
                }
            }
            other => other,
        };

        // Constant string indexing folds.
        if let (
            Operand::Const {
                value: Value::String(s),
                ..
            },
            Operand::Const {
                value: Value::Int(i),
                ..
            },
        ) = (&base_op, &index_op)
            && (*i as usize) < s.len()
        {
            return Ok(Operand::int(s[*i as usize] as i128, TypeId::U8));
        }

        let bty = base_op.ty();
        let lifetime_index = match &index_op {
            Operand::Const {
                value: Value::Int(i),
                ..
            } => Some(*i),
            _ => None,
        };
        let lifetime_region = if !f.type_only
            && matches!(
                self.ty.types.kind(bty),
                TypeKind::Array { .. } | TypeKind::String
            ) {
            match &base_op {
                Operand::Place {
                    addr, ..
                } => Some(*addr),
                _ => None,
            }
        } else {
            None
        };
        // `operator []` when one matches, else `operator *[]` dereferenced.
        let getter =
            self.try_index_operator_overload(f, scope, "[]", &base_op, bty, &index_op, span);

        if let Ok(Some(result)) = getter {
            return Ok(result);
        }

        if let Some(result) =
            self.try_pointer_index_operator(f, scope, &base_op, &index_op, span)?
        {
            return Ok(result);
        }

        // A pointer indexes its memory when no operator for the pointee fits.
        if self.ty.types.pointee(bty).is_none() {
            getter?;
        }

        let index_op = self.settle_untyped(index_op, Some(TypeId::S64));
        let ity = index_op.ty();

        if !self.ty.types.is_integer(ity)
            && !matches!(
                self.ty.types.kind(self.ty.types.repr(ity)),
                TypeKind::Enum(_)
            )
        {
            return err(
                Code::ArrayIndex,
                index_span,
                format!(
                    "array index must be an integer, found {}",
                    self.ty.types.name(ity)
                ),
            );
        }

        let index_op = self.explicit_cast(
            f,
            index_op,
            TypeId::S64,
            ast::CastFlags {
                no_check: true,
                ..Default::default()
            },
            span,
        )?;
        let (_, idx) = self.rvalue(f, index_op, span)?;
        let element = self.decide_element(f, bty, (lifetime_index, index_span), span)?;

        f.nodes
            .operate(&self.node_pool, Operation::Element(element));
        let (data, addr) = self.lower_element(f, base_op, idx, element, span)?;
        let elem = element.ty;

        if let Some(record) = &mut f.lifetimes
            && let Some(region) = lifetime_region
        {
            record.elements.insert(addr, (region, bty));
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Index {
                    base: region,
                    result: addr,
                    base_ty: bty,
                    result_ty: elem,
                    index: lifetime_index.and_then(|i| i64::try_from(i).ok()),
                    subscript: idx,
                },
            );
        }

        if self.ty.types.is_pointer(bty)
            && !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Offset {
                    value: addr,
                    source: data,
                    stride: elem,
                    offset: lifetime_index.and_then(|i| i64::try_from(i).ok()),
                    span,
                },
            );
        }

        if !f.type_only
            && self.ty.types.is_pointer(bty)
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::ReadMemory {
                    value: data,
                    span,
                },
            );
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Indirect {
                    place: addr,
                    ty: elem,
                },
            );
        }

        Ok(Operand::Place {
            ty: elem,
            addr,
        })
    }
}
