//! Coercing operands to a target type.
use super::numeric_conv;
use crate::diagnostics::Code;
use crate::ir::Ty;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId, Value, ir};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// Perform an allowed conversion at runtime.
    pub(super) fn coerce(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
    ) -> Result<Operand> {
        let from = op.ty();

        if to == TypeId::ANY {
            return self.box_any(f, op, span);
        }

        if let Some(converted) = self.wide_cast(f, op.clone(), to, span)? {
            return Ok(converted);
        }

        let op = if matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        ) {
            self.settle_untyped(op, Some(to))
        } else {
            op
        };
        let from = if op.ty() == from {
            from
        } else {
            op.ty()
        };
        let fk = self.ty.types.kind(from).clone();
        let tk = self.ty.types.kind(to).clone();

        match (&fk, &tk) {
            (
                TypeKind::Array {
                    kind: ArrayKind::Fixed(n),
                    ..
                },
                TypeKind::Array {
                    kind: ArrayKind::View,
                    ..
                },
            ) => {
                let n = *n;
                // A constant literal viewed as `[] T` lives in its own writable global, as in jai:
                // the view outlives the procedure (`return .["a", "b"];`) and may be written.
                let addr = match &op {
                    Operand::Const {
                        value: Value::Bytes(agg),
                        ..
                    } if n > 0 => {
                        let size = self.size_of(from, span)?;
                        let align = self.align_of(from, span)?;
                        let name = format!("array_literal.{}", self.out.program.globals.len());
                        let global = self.out.program.add_global(ir::Global {
                            name,
                            size,
                            align,
                            init: agg.bytes.clone(),
                            relocs: agg.relocs.clone(),
                            read_only: false,
                            export: None,
                            section: None,
                        });

                        f.b.global_addr(global)
                    }
                    _ => self.address_of(f, op, span)?.1,
                };
                // An empty array views no storage (`.[]` is a null view, not a dangling address).
                let addr = if n == 0 {
                    f.b.iconst(Ty::Ptr, 0)
                } else {
                    addr
                };
                let view = self.view_slot(f);
                let count = f.b.iconst(Ty::I64, n);

                f.b.store(Ty::I64, view, count);
                let data = self.view_data_at(f, view);

                f.b.store(Ty::Ptr, data, addr);
                f.lifetime_view(view, addr, from, to, span);
                Ok(Operand::Value {
                    ty: to,
                    val: view,
                })
            }
            (
                TypeKind::Array {
                    kind: ArrayKind::Resizable,
                    ..
                },
                TypeKind::Array {
                    kind: ArrayKind::View,
                    ..
                },
            ) => {
                // A resizable array starts with (count, data): reuse its prefix.
                let (_, addr) = self.address_of(f, op, span)?;

                f.lifetime_view(addr, addr, from, to, span);
                Ok(Operand::Value {
                    ty: to,
                    val: addr,
                })
            }
            (
                TypeKind::Array {
                    kind: ArrayKind::View,
                    ..
                },
                TypeKind::Array {
                    kind: ArrayKind::Resizable,
                    ..
                },
            ) => {
                // The resizable array borrows the view's storage: it has no capacity and no
                // allocator, so the first growth copies into storage of its own and nothing
                // frees the borrowed memory.
                let (_, view) = self.rvalue(f, op, span)?;
                let layout = self.ty.types.builtins();
                let (view_layout, resizable) = (layout.view, layout.resizable);
                let count_at = f.b.ptr_offset(view, view_layout.count);
                let count = f.b.load(Ty::I64, count_at);
                let data_at = f.b.ptr_offset(view, view_layout.data);
                let data = f.b.load(Ty::Ptr, data_at);
                let slot = f.b.alloca(resizable.size, resizable.align);

                f.b.zero(slot, resizable.size);

                let count_to = f.b.ptr_offset(slot, resizable.count);
                let data_to = f.b.ptr_offset(slot, resizable.data);

                f.b.store(Ty::I64, count_to, count);
                f.b.store(Ty::Ptr, data_to, data);
                f.lifetime_view(slot, view, from, to, span);
                Ok(Operand::Value {
                    ty: to,
                    val: slot,
                })
            }
            (
                TypeKind::Array {
                    kind: ArrayKind::Fixed(_),
                    ..
                },
                TypeKind::Pointer(_),
            ) => {
                let (_, addr) = self.address_of(f, op, span)?;

                Ok(Operand::Value {
                    ty: to,
                    val: addr,
                })
            }
            (TypeKind::Struct(_), _) => {
                let offset = self.subtype_offset(from, to, span)?.unwrap();
                let (_, addr) = self.address_of(f, op, span)?;
                let field = f.b.ptr_offset(addr, offset);

                Ok(Operand::Place {
                    ty: to,
                    addr: field,
                })
            }
            (TypeKind::Pointer(inner), TypeKind::Struct(_)) => {
                let offset = if *inner == to {
                    0
                } else {
                    self.subtype_offset(*inner, to, span)?.unwrap()
                };
                let (_, v) = self.rvalue(f, op, span)?;

                Ok(Operand::Place {
                    ty: to,
                    addr: f.b.ptr_offset(v, offset),
                })
            }
            (TypeKind::Pointer(inner), TypeKind::Pointer(target))
                if *target != TypeId::VOID
                    && *inner != TypeId::VOID
                    && self.as_offset(*inner, *target).is_none()
                    && self.as_offset(*inner, to).is_some() =>
            {
                // `*Wrapper` → its `#as` or `using` member's pointer value: load the member.
                let offset = self.subtype_offset(*inner, to, span)?.unwrap();
                let (_, v) = self.rvalue(f, op, span)?;

                Ok(Operand::Place {
                    ty: to,
                    addr: f.b.ptr_offset(v, offset),
                })
            }
            (TypeKind::Pointer(inner), TypeKind::Pointer(target))
                if *target != TypeId::VOID
                    && *inner != TypeId::VOID
                    && self.as_offset(*inner, *target).is_none()
                    && self.as_pointer_member(*inner, *target).is_some() =>
            {
                // `*Wrapper` → a base of what its `#as` pointer member points to: load the
                // member, then move to the base inside the pointee.
                let (offset, member_ty, base) = self.as_pointer_member(*inner, *target).unwrap();
                let (_, v) = self.rvalue(f, op, span)?;
                let member = Operand::Place {
                    ty: member_ty,
                    addr: f.b.ptr_offset(v, offset),
                };
                let (_, pointee) = self.rvalue(f, member, span)?;

                Ok(Operand::Value {
                    ty: to,
                    val: f.b.ptr_offset(pointee, base),
                })
            }
            (TypeKind::Pointer(inner), TypeKind::Pointer(target))
                if *target != TypeId::VOID && *inner != TypeId::VOID =>
            {
                // Unrelated pointee types have no `#as` or `using` path between them: the cast
                // keeps the address as it is.
                let offset = self.subtype_offset(*inner, *target, span)?.unwrap_or(0);
                let (_, v) = self.rvalue(f, op, span)?;
                let val = f.b.ptr_offset(v, offset);

                f.lifetime_copy(val, v);
                Ok(Operand::Value {
                    ty: to,
                    val,
                })
            }
            // `*Wrapper` → the value of its `#as` or `using` member (`#as id: u32`).
            (TypeKind::Pointer(inner), _)
                if self.ty.types.as_struct(*inner).is_some()
                    && self.as_offset(*inner, to).is_some() =>
            {
                let offset = self.subtype_offset(*inner, to, span)?.unwrap();
                let (_, v) = self.rvalue(f, op, span)?;

                Ok(Operand::Place {
                    ty: to,
                    addr: f.b.ptr_offset(v, offset),
                })
            }
            _ => self.scalar_convert(f, op, to, span),
        }
    }

    /// Numeric/pointer conversion between scalar register classes.
    pub(in crate::sema) fn scalar_convert(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        span: Span,
    ) -> Result<Operand> {
        let from = op.ty();
        let (_, v) = self.rvalue(f, op, span)?;
        let (Some(ft), Some(tt)) = (self.ir_ty(from), self.ir_ty(to)) else {
            if self.ty.types.repr(from) == self.ty.types.repr(to) {
                return Ok(Operand::Value {
                    ty: to,
                    val: v,
                });
            }

            let d = Diagnostic::new(
                Code::TypeMismatch,
                span,
                format!(
                    "cannot convert {} to {}",
                    self.ty.types.name(from),
                    self.ty.types.name(to)
                ),
            );

            return Err(Box::new(self.with_declaration_notes(
                d,
                (from, "source"),
                (to, "target"),
            )));
        };
        let fsigned = self.ty.types.int_info(from).is_some_and(|(_, s)| s);
        let tsigned = self.ty.types.int_info(to).is_some_and(|(_, s)| s);
        let val = numeric_conv(f, v, ft, tt, fsigned, tsigned, &self.options.layout());
        // A pointer, or an integer handle resized in passing, still names what it did before.
        let kept = |t| self.ty.types.is_pointer(t);
        let integers =
            self.ty.types.int_info(from).is_some() && self.ty.types.int_info(to).is_some();

        if (kept(from) && kept(to)) || integers {
            f.lifetime_copy(val, v);
        }

        Ok(Operand::Value {
            ty: to,
            val,
        })
    }
}
