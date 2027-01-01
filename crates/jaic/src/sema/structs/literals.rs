//! Struct and array literals, and writing values into constant images.
use super::model::PathStep;
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::few::Few;
use crate::ide::Recorder;
use crate::sema::code_export::Expression;
use crate::sema::err_help;
use crate::sema::expr::EXPR_POLL_INTERVAL;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::value::Aggregate;
use crate::sema::{
    Arc, Compiler, Diagnostic, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, ir, procs,
};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// How many positional values a literal of `ty` must give: up to the last field with no
    /// initializer of its own. Overlays and union members need none.
    pub(in crate::sema) fn positional_values_needed(&self, ty: TypeId) -> usize {
        match self.ty.types.as_struct(self.ty.types.repr_struct(ty)) {
            Some(st) if !self.ty.types.struct_info(st).is_union => {
                let fields = &self.ty.types.struct_info(st).fields;
                let inits = &self.ty.struct_asts[&st].inits;

                // Overlays take no positional value, so they do not count toward the position.
                fields
                    .iter()
                    .zip(inits)
                    .filter(|(field, _)| field.takes_literal_value())
                    .enumerate()
                    .filter(|(_, (_, (init, _)))| init.is_none())
                    .map(|(i, _)| i + 1)
                    .max()
                    .unwrap_or(0)
            }
            _ => 0,
        }
    }

    /// For each member [`Self::positional_members`] lists: whether it has an initializer.
    pub(in crate::sema) fn positional_member_defaults(&self, ty: TypeId) -> Vec<bool> {
        match self.ty.types.as_struct(self.ty.types.repr_struct(ty)) {
            Some(st) => self
                .ty
                .types
                .struct_info(st)
                .fields
                .iter()
                .zip(&self.ty.struct_asts[&st].inits)
                .filter(|(field, _)| field.takes_literal_value())
                .map(|(_, (init, _))| init.is_some())
                .collect(),
            None => Vec::new(),
        }
    }

    /// The members that positional values of a literal of `ty` fill, in order. Overlays share
    /// the storage of another member and take no value of their own.
    pub(in crate::sema) fn positional_members(
        &mut self,
        ty: TypeId,
        span: Span,
    ) -> Result<Vec<(Option<Sym>, TypeId, u64)>> {
        Ok(
            match self.ty.types.as_struct(self.ty.types.repr_struct(ty)) {
                Some(s) => self
                    .ty
                    .types
                    .struct_info(s)
                    .fields
                    .iter()
                    .filter(|f| f.takes_literal_value())
                    .map(|f| (f.name, f.ty, f.offset))
                    .collect(),
                None => self
                    .builtin_members(self.ty.types.repr(ty), span)?
                    .into_iter()
                    .map(|(n, t, o)| (Some(n), t, o))
                    .collect(),
            },
        )
    }

    /// Checks a struct literal `Type.{...}`, or `.{...}` whose type comes from `expected`. Fails with `StructCannotInferType` when neither gives a type.
    pub fn check_struct_literal(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        (ty_expr, args): (Option<&ast::Expr>, &[ast::Arg]),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let ty = match ty_expr {
            Some(t) => self.eval_type_in(f, scope, t)?,
            None => match expected {
                Some(t) => t,
                None => {
                    return err(
                        Code::StructCannotInferType,
                        span,
                        "cannot infer the type of `.{...}` here; write `Type.{...}`",
                    );
                }
            },
        };

        if ty_expr.is_none()
            && matches!(
                self.ty.types.kind(ty),
                TypeKind::Array {
                    kind: ArrayKind::Resizable,
                    ..
                }
            )
        {
            self.reject_struct_literal_as_dynamic_array(span, ty);
        }

        let size = self.size_of(ty, span)?;
        let members = self.positional_members(ty, span)?;

        if members.is_empty()
            && !args.is_empty()
            && self
                .ty
                .types
                .as_struct(self.ty.types.repr_struct(ty))
                .is_none()
        {
            return err_help(
                Code::StructCannotUseLiteral,
                span,
                format!(
                    "a struct literal cannot make a `{}`",
                    self.ty.types.name(ty)
                ),
                "`Type.{ ... }` fills a struct or union; for a number or pointer write the value itself",
            );
        }

        // Check each argument against its member type.
        let mut values: Vec<(Few<PathStep>, TypeId, Operand, Span)> = Vec::new();
        let mut positional = 0;
        // `.{a.b = v, xs[1] = w}`: assigned after the ordinary fields.
        let (targeted, args): (Vec<&ast::Arg>, Vec<&ast::Arg>) =
            args.iter().partition(|a| a.target.is_some());

        let mut named = None;

        for (k, arg) in args.iter().enumerate() {
            if let Some(name) = &arg.name {
                named = named.or(Some(name));
            } else if let Some(name) = named {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::StructValueAfterName,
                        arg.value.span,
                        "a value with no name follows a named one in a struct literal",
                    )
                    .with_note(name.span, "the first named value is here")
                    .with_help("name this value too, as in `member = value`"),
                ));
            }

            let (path, mty) = if let Some(n) = arg.name {
                // The type a field name here belongs to, for completing it.
                self.ed.inferred(n.span, ty);

                match self.find_member(ty, n.name, n.span)? {
                    Some(m) => {
                        self.ide_note_member_use(n.span, ty, n.name);
                        self.ide_note_member_ref(n.span, n.name, m.1);
                        m
                    }
                    None => {
                        return Err(Box::new(self.no_member(ty, n.name, n.span)));
                    }
                }
            } else {
                let Some(&(_, mty, off)) = members.get(positional) else {
                    return Err(self.too_many_values(ty, &members, &args, k));
                };

                positional += 1;
                let mut path = Few::one(PathStep::Offset(off));

                if self.under_aligned(ty, off, mty, arg.value.span)? {
                    path.push(PathStep::UnderAligned);
                }

                (path, mty)
            };
            let op = self.check_expr(f, scope, &arg.value, Some(mty))?;
            let op = self.convert(f, op, mty, &arg.value)?;

            values.push((path, mty, op, arg.value.span));
        }

        // A literal of an untagged union sets one member: two values that cover the same storage
        // would silently keep only the last.
        if self
            .ty
            .types
            .as_struct(self.ty.types.repr_struct(ty))
            .is_some_and(|st| self.ty.types.struct_info(st).is_union)
        {
            let mut covered: Vec<(u64, u64)> = Vec::new();

            for (path, mty, _, vspan) in &values {
                let ([PathStep::Offset(start)] | [PathStep::Offset(start), PathStep::UnderAligned]) =
                    path.as_slice()
                else {
                    continue;
                };
                let end = *start + self.size_of(*mty, *vspan)?;

                if covered.iter().any(|&(s, e)| *start < e && s < end) {
                    return err(
                        Code::StructUnionMembersOverlap,
                        *vspan,
                        format!(
                            "this value overlaps another in the literal of union {}; set one member",
                            self.ty.types.name(ty)
                        ),
                    );
                }

                covered.push((*start, end));
            }
        }

        // A field with no initializer of its own needs a positional value; trailing fields with
        // one may be left out, and an overlay shares another field's storage.
        let needed = self.positional_values_needed(ty);

        if positional > 0 && positional < needed && values.len() == positional {
            return Err(self.too_few_values(ty, &members, (positional, needed), span));
        }

        // Members past the last one without an initializer may be left to their defaults by
        // name only; a positional literal needs a value for each one.
        if positional > 0
            && positional < members.len()
            && values.len() == positional
            && self
                .ty
                .types
                .as_struct(self.ty.types.repr_struct(ty))
                .is_some_and(|st| !self.ty.types.struct_info(st).is_union)
        {
            self.reject_positional_literal_leaves_defaults(&members, positional, span);
        }

        let all_const = values.iter().all(|(path, _, op, _)| {
            path.iter().all(|s| !matches!(s, PathStep::Deref))
                && (op.is_const() || matches!(op, Operand::Procs(p) if p.len() == 1))
        });

        if all_const && targeted.is_empty() {
            let mut agg = match self.default_initializer(ty, span)? {
                Some(img) => (*img).clone(),
                None => Aggregate::zeroed(size, span)?,
            };

            for (path, mty, op, vspan) in &values {
                let offset: u64 = path
                    .iter()
                    .map(|s| {
                        if let PathStep::Offset(o) = s {
                            *o
                        } else {
                            0
                        }
                    })
                    .sum();
                let value = match op {
                    Operand::Procs(p) => Value::Proc(p[0]),
                    other => other.const_value().unwrap(),
                };

                self.write_value(&mut agg, offset, &value, *mty, *vspan)?;
            }

            return Ok(Operand::Const {
                ty,
                value: Value::Bytes(Arc::new(agg)),
                untyped: false,
                origin: Origin::Computed,
            });
        }

        let align = self.align_of(ty, span)?;
        let tmp = f.b.alloca(size.max(1), align);

        self.init_default(f, ty, tmp, span)?;

        for (path, mty, op, vspan) in values {
            let at = self.apply_path(f, tmp, &path);

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
                && let [PathStep::Offset(offset)]
                | [PathStep::Offset(offset), PathStep::UnderAligned] = path.as_slice()
                && let Some((Some(name), ..)) = members
                    .iter()
                    .find(|(_, member_ty, off)| member_ty == &mty && off == offset)
            {
                use crate::ide::lifetimes::{LifetimeEvent, LifetimeOperand};
                record.push(
                    f.b.current,
                    LifetimeEvent::Field {
                        base: LifetimeOperand::Place(tmp),
                        result: LifetimeOperand::Place(at),
                        name: *name,
                        indirect: false,
                        descriptor: matches!(
                            self.ty.types.kind(ty),
                            TypeKind::Array { .. } | TypeKind::String
                        ),
                        base_ty: ty,
                        result_ty: mty,
                        span: vspan,
                    },
                );
            }

            let (_, v) = self.rvalue(f, op, vspan)?;

            self.store_value(f, mty, at, v, vspan)?;
        }

        for arg in targeted {
            let target = arg.target.as_ref().unwrap();
            let Operand::Place {
                ty: pty,
                addr,
            } = self
                .literal_target(f, scope, ty, tmp, target)?
                .without_callable()
            else {
                return err_help(
                    Code::StructFieldTarget,
                    target.span,
                    "this literal member cannot be assigned a value",
                    "name a member that holds a value, not a constant or a computed property such as `count`",
                );
            };
            let op = self.check_expr(f, scope, &arg.value, Some(pty))?;
            let op = self.convert(f, op, pty, &arg.value)?;
            let (_, v) = self.rvalue(f, op, arg.value.span)?;

            self.store_value(f, pty, addr, v, arg.value.span)?;
        }

        Ok(Operand::Value {
            ty,
            val: tmp,
        })
    }

    /// The place a literal field target (`a.b`, `xs[i]`) names inside the
    /// literal being built at `base`.
    fn literal_target(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        ty: TypeId,
        base: ir::Val,
        target: &ast::Expr,
    ) -> Result<Operand> {
        match &target.kind {
            E::Ident(name, _) => {
                self.ed.inferred(target.span, ty);
                self.ide_note_member_use(target.span, ty, *name);
                let whole = Operand::Place {
                    ty,
                    addr: base,
                };
                let field = self.member_access(f, scope, whole, *name, target.span)?;

                self.ide_note_member_ref(target.span, *name, field.ty());
                Ok(field)
            }
            E::Member(inner, member, _) => {
                let inner = self.literal_target(f, scope, ty, base, inner)?;

                self.ide_note_receiver(member.span, &inner);
                self.ide_note_member_use(member.span, inner.ty(), member.name);
                let field = self.member_access(f, scope, inner, member.name, member.span)?;

                self.ide_note_member_ref(member.span, member.name, field.ty());
                Ok(field)
            }
            E::Index(inner, index) => {
                let inner = self.literal_target(f, scope, ty, base, inner)?;
                let index_op = self.check_expr(f, scope, index, Some(TypeId::S64))?;

                self.index_operand(f, scope, inner, index_op, index.span, target.span)
            }
            _ => err(
                Code::InternalError,
                target.span,
                "a literal field target must be a member or index path",
            ),
        }
    }

    /// An element naming something (`.[sys_a, sys_b]` against `[N] Code`) in an array of `Code`
    /// is the code of that name, as an argument for a `Code` parameter is.
    fn quoted_code_element(
        &mut self,
        scope: ScopeId,
        element: &ast::Expr,
        elem_ty: Option<TypeId>,
    ) -> Option<Operand> {
        if elem_ty != Some(TypeId::CODE) || !matches!(element.kind, E::Ident(_, _) | E::Member(..))
        {
            return None;
        }

        if let Ok(op) = self.check_expr_no_emit(scope, element)
            && op.ty() == TypeId::CODE
        {
            return None;
        }

        let id = self.add_code(Arc::new(ast::CodeBody::Expr(element.clone())), scope);

        Some(Operand::Const {
            ty: TypeId::CODE,
            value: Value::Code(id),
            untyped: false,
            origin: Origin::Computed,
        })
    }

    /// Checks an array literal `Type.[...]`, or `.[...]`. The element type comes from the written type or from an array type in `expected`.
    pub fn check_array_literal(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        (ty_expr, elems): (Option<&ast::Expr>, &[ast::Expr]),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let elem_ty = match ty_expr {
            Some(t) => Some(self.eval_type_in(f, scope, t)?),
            None => match expected.map(|e| self.ty.types.kind(self.ty.types.repr(e)).clone()) {
                Some(TypeKind::Array {
                    elem, ..
                }) => Some(elem),
                _ => None,
            },
        };

        if let Some(elem) = elem_ty
            && let Some(agg) = self.literal_int_table(f, elem, elems, span)?
        {
            let ty = self.array_literal_type(elem, elems.len() as u64, ty_expr, expected);

            return Ok(Operand::Const {
                ty,
                value: Value::Bytes(Arc::new(agg)),
                untyped: false,
                origin: Origin::Computed,
            });
        }

        let mut ops = Vec::new();
        let mut elem_ty = elem_ty;
        // With no element type written, the constants `#run` computed and the literals before
        // any typed element take one type together (`join_untyped`), so these are converted
        // once all of them are seen.
        let mut constants: Option<Operand> = None;
        let mut pending = Vec::new();

        for e in elems {
            let op = match self.quoted_code_element(scope, e, elem_ty) {
                Some(code) => code,
                None => self.check_expr(f, scope, e, elem_ty)?,
            };

            let number = matches!(
                op,
                Operand::Const {
                    value: Value::Int(_),
                    untyped: true,
                    ..
                }
            );

            if elem_ty.is_none() {
                constants = number.then(|| op.clone());

                let settled = self.settle_untyped(op.clone(), None);

                elem_ty = Some(match &settled {
                    Operand::Procs(p) if p.len() == 1 => self.proc_type(p[0], e.span)?,
                    other => other.ty(),
                });
            }

            if let Some(seen) = &constants
                && number
            {
                if let Some(joined) = self.ty.join_untyped(seen, &op) {
                    constants = Some(Operand::Const {
                        ty: joined,
                        value: seen.const_value().unwrap(),
                        untyped: true,
                        origin: Origin::Run,
                    });
                    elem_ty = Some(joined);
                }

                // A constant emits no code, so it can be converted later.
                pending.push((ops.len(), e));
                ops.push((op, e.span));

                continue;
            }

            constants = None;

            let op = self.convert(f, op, elem_ty.unwrap(), e)?;

            ops.push((op, e.span));
        }

        // The joined type holds every one of them, whichever came first (`.[1, 300, N]` with a
        // `u8` `N` that `#run` computed).
        for &(i, _) in &pending {
            if let Some(Value::Int(value)) = ops[i].0.const_value()
                && let Some(ty) = elem_ty
            {
                elem_ty = Some(self.ty.wide_enough(ty, value));
            }
        }

        for (i, e) in pending {
            ops[i].0 = self.convert(f, ops[i].0.clone(), elem_ty.unwrap(), e)?;
        }

        let Some(elem) = elem_ty else {
            return err_help(
                Code::StructCannotInferElement,
                span,
                "cannot infer the element type of an empty array literal",
                "write the type, as in `int.[]`",
            );
        };
        let n = ops.len() as u64;
        let ty = self.array_literal_type(elem, n, ty_expr, expected);
        let esize = self.size_of(elem, span)?;

        if ops
            .iter()
            .all(|(op, _)| op.is_const() || matches!(op, Operand::Procs(p) if p.len() == 1))
        {
            let mut agg = Aggregate::zeroed(esize.saturating_mul(n), span)?;

            for (i, (op, vspan)) in ops.iter().enumerate() {
                let value = match op {
                    Operand::Procs(p) => Value::Proc(p[0]),
                    other => other.const_value().unwrap(),
                };

                self.write_first_value(&mut agg, i as u64 * esize, &value, elem, *vspan)?;
            }

            return Ok(Operand::Const {
                ty,
                value: Value::Bytes(Arc::new(agg)),
                untyped: false,
                origin: Origin::Computed,
            });
        }

        let align = self.align_of(elem, span)?;
        let tmp = f.b.alloca((esize * n).max(1), align);

        for (i, (op, vspan)) in ops.into_iter().enumerate() {
            let at = f.b.ptr_offset(tmp, i as u64 * esize);
            let (_, v) = self.rvalue(f, op, vspan)?;

            self.store_value(f, elem, at, v, vspan)?;
        }

        Ok(Operand::Value {
            ty,
            val: tmp,
        })
    }

    /// The type of a literal of `n` elements of type `elem`.
    fn array_literal_type(
        &mut self,
        elem: TypeId,
        n: u64,
        ty_expr: Option<&ast::Expr>,
        expected: Option<TypeId>,
    ) -> TypeId {
        let ty = self.ty.types.array(elem, ArrayKind::Fixed(n));

        // `g: Grid3i = .[1, 4, 9]`: a literal takes a `#type,distinct` variant of its own type.
        match expected {
            Some(e)
                if ty_expr.is_none()
                    && matches!(self.ty.types.kind(e), TypeKind::Distinct(_))
                    && self.ty.types.repr(e) == ty =>
            {
                e
            }
            _ => ty,
        }
    }

    /// A table of integer literals, `u16.[0, 1, ...]`, that all fit the element type, written
    /// as bytes. Checking each as an expression costs far more than the table does, and finds
    /// nothing here: no error, no warning, and no fact anything asks for. `None` leaves the
    /// table to that check, as when an element is anything else, or an editor or typed code
    /// wants each element.
    fn literal_int_table(
        &mut self,
        f: &FnCtx,
        elem: TypeId,
        elems: &[ast::Expr],
        span: Span,
    ) -> Result<Option<Aggregate>> {
        let TypeKind::Int {
            bits: bits @ ..=64,
            signed,
        } = *self.ty.types.kind(elem)
        else {
            return Ok(None);
        };
        let at = Expression {
            code: f.expression_code,
            proc: f.proc,
            scope: f.expression_scope,
            type_only: f.type_only,
        };

        if self.ed.is_live() || self.expression_types_wanted(at) {
            return Ok(None);
        }

        let (min, max) = if signed {
            (-1i128 << (bits - 1), (1i128 << (bits - 1)) - 1)
        } else {
            (0, (1i128 << bits) - 1)
        };
        let size = usize::from(bits / 8);
        let count = elems.len() as u64;
        let mut table = Aggregate::zeroed((size as u64).saturating_mul(count), span)?;

        for (chunk, images) in elems.chunks(usize::from(EXPR_POLL_INTERVAL)).zip(
            table
                .bytes
                .chunks_mut(size * usize::from(EXPR_POLL_INTERVAL)),
        ) {
            self.check_not_stopped(chunk[0].span)?;

            for (element, image) in chunk.iter().zip(images.chunks_mut(size)) {
                let Some(value) = int_literal(element).filter(|v| (min..=max).contains(v)) else {
                    return Ok(None);
                };

                self.options.layout.write_uint(image, value as u64);
            }
        }

        crate::stats::LITERAL_TABLE_ELEMENTS.add(count);
        Ok(Some(table))
    }

    // Constant images

    /// Write a constant `value` of type `ty` into `agg` at `offset`, over what is there.
    pub fn write_value(
        &mut self,
        agg: &mut Aggregate,
        offset: u64,
        value: &Value,
        ty: TypeId,
        span: Span,
    ) -> Result<()> {
        // Overwriting (a literal field over the struct's default): drop the old pointers and
        // bytes there. A pointer is written as a relocation, which adds the bytes under it, so a
        // default left there (another union member's) would offset the pointer.
        if !matches!(value, Value::Void) {
            let size = self.size_of(ty, span)?;

            drop_pointers(agg, offset, size);
            agg.bytes[offset as usize..][..size as usize].fill(0);
        }

        self.write_first_value(agg, offset, value, ty, span)
    }

    /// [`Self::write_value`] into bytes of `agg` nothing was written to yet. It does not look for
    /// pointers to drop, which takes a step for each one `agg` holds: a table of `n` elements
    /// is filled in `n` steps, not `n * n`.
    pub fn write_first_value(
        &mut self,
        agg: &mut Aggregate,
        offset: u64,
        value: &Value,
        ty: TypeId,
        span: Span,
    ) -> Result<()> {
        let size = self.size_of(ty, span)?;
        let o = offset as usize;
        let r = self.ty.types.repr(ty);

        match value {
            Value::Int(i) => {
                if self.ty.types.is_float(r) {
                    return self.write_first_value(agg, offset, &Value::float(*i as f64), ty, span);
                }

                let n = size.min(8) as usize;

                self.options
                    .layout
                    .write_uint(&mut agg.bytes[o..o + n], *i as u64);
            }
            Value::Float(x) => {
                if r == TypeId::F32 {
                    self.options
                        .layout
                        .write_f32(&mut agg.bytes[o..], x.value() as f32);
                } else {
                    self.options
                        .layout
                        .write_f64(&mut agg.bytes[o..], x.value());
                }
            }
            Value::Bool(b) => agg.bytes[o] = *b as u8,
            // Cleared above, so `null` over a default (a union member sharing a string's
            // storage) leaves zeros.
            Value::Null | Value::Void => {}
            Value::String(s) => {
                if r != TypeId::STRING {
                    return err(
                        Code::InternalError,
                        span,
                        format!(
                            "string constant cannot initialize {}",
                            self.ty.types.name(ty)
                        ),
                    );
                }

                let view = self.ty.types.builtins().view;

                self.options
                    .layout
                    .write_u64(&mut agg.bytes[o + view.count as usize..], s.len() as u64);

                if !s.is_empty() {
                    let g = self.out.string_global(s);

                    agg.relocs.push(ir::Reloc {
                        offset: offset + view.data,
                        target: ir::RelocTarget::Global(g),
                        addend: 0,
                    });
                }
            }
            Value::Type(t) => {
                let g = self.type_info_global(*t, span)?;

                agg.relocs.push(ir::Reloc {
                    offset,
                    target: ir::RelocTarget::Global(g),
                    addend: 0,
                });
            }
            Value::Proc(p) => {
                let target = match self.proc_func(*p, span)? {
                    procs::ProcTarget::Func(id) => ir::RelocTarget::Func(id),
                    procs::ProcTarget::Foreign(id) => ir::RelocTarget::Foreign(id),
                };

                agg.relocs.push(ir::Reloc {
                    offset,
                    target,
                    addend: 0,
                });
            }
            Value::Bytes(inner) => write_first_agg(agg, offset, inner),
            Value::Code(c) => {
                // The number is this compile's: the body cannot be kept for another.
                self.effects_taint();
                self.options
                    .layout
                    .write_ptr(&mut agg.bytes[o..], c.0 as u64);
            }
            Value::Scope(_) => return crate::sema::lower::scope_at_runtime(span),
        }

        Ok(())
    }
}

/// The value of `element` when it is an integer literal, or one negated.
fn int_literal(element: &ast::Expr) -> Option<i128> {
    let literal = |e: &ast::Expr| match &e.kind {
        E::Int(v, _) => i128::try_from(v.get()).ok(),
        _ => None,
    };

    match &element.kind {
        E::Unary(ast::UnOp::Neg, inner) => literal(inner).map(|v| -v),
        _ => literal(element),
    }
}

/// The image being built in `slot`, allocated (zeroed, `size` bytes) on first use.
pub(super) fn image_of(
    slot: &mut Option<Aggregate>,
    size: u64,
    span: Span,
) -> Result<&mut Aggregate> {
    if slot.is_none() {
        *slot = Some(Aggregate::zeroed(size, span)?);
    }

    Ok(slot.as_mut().unwrap())
}

/// Drop the pointers in the `size` bytes of `agg` at `offset`.
fn drop_pointers(agg: &mut Aggregate, offset: u64, size: u64) {
    agg.relocs
        .retain(|r| r.offset < offset || r.offset >= offset + size);
}

/// Copy a nested aggregate image into `agg` at `offset`, over what is there.
pub(crate) fn write_agg(agg: &mut Aggregate, offset: u64, inner: &Aggregate) {
    drop_pointers(agg, offset, inner.bytes.len() as u64);
    write_first_agg(agg, offset, inner);
}

/// [`write_agg`] into bytes of `agg` nothing was written to yet: it does not look for pointers to
/// drop.
pub(crate) fn write_first_agg(agg: &mut Aggregate, offset: u64, inner: &Aggregate) {
    let o = offset as usize;

    agg.bytes[o..o + inner.bytes.len()].copy_from_slice(&inner.bytes);

    for r in &inner.relocs {
        agg.relocs.push(ir::Reloc {
            offset: r.offset + offset,
            target: r.target,
            addend: r.addend,
        });
    }
}

pub(super) fn const_operand(value: Value, ty: TypeId) -> Operand {
    match value {
        Value::Type(t) => Operand::Type(t),
        value => Operand::Const {
            ty,
            value,
            untyped: false,
            origin: Origin::Computed,
        },
    }
}
