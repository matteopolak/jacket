//! Coercing operands to a target type.
use super::{Conversion, Facts, numeric_conv};
use crate::diagnostics::Code;
use crate::ir::Ty;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::value::Aggregate;
use crate::sema::{Arc, Compiler, Diagnostic, Result, Span, TypeId, Value, ir};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// Perform an allowed conversion at runtime.
    pub(super) fn coerce(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        conv: Conversion,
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
        // A literal settled to the target's type converts as that type does.
        let conv = if op.ty() == from {
            conv
        } else {
            self.classify(op.ty(), Facts::value(false), to)
                .unwrap_or(Conversion::Exact)
        };
        let from = op.ty();
        let fk = self.ty.types.kind(from).clone();

        if matches!(
            conv,
            Conversion::StructSubtype
                | Conversion::PointerMember
                | Conversion::PointerMemberBase
                | Conversion::Deref
                | Conversion::ArgumentDeref
        ) {
            self.note_converting_members(self.ty.types.pointee(from).unwrap_or(from));
        }

        match (conv, &fk) {
            (
                Conversion::View,
                TypeKind::Array {
                    kind: ArrayKind::Fixed(n),
                    ..
                },
            ) => {
                let n = *n;

                // A constant literal viewed as `[] T` lives in its own writable global:
                // the view outlives the procedure (`return .["a", "b"];`) and may be written.
                // The view is a constant too, so a literal that holds it (a struct with a
                // `[] T` field, in an array literal) stays constant and static.
                if let Operand::Const {
                    value: Value::Bytes(agg),
                    ..
                } = &op
                {
                    let view = self.ty.types.builtins().view;
                    let mut image = Aggregate::zeroed(view.size, span)?;

                    self.options
                        .layout
                        .write_u64(&mut image.bytes[view.count as usize..], n);

                    // An empty array views no storage (`.[]` is a null view, not a dangling address).
                    if n > 0 {
                        let size = self.size_of(from, span)?;
                        let align = self.align_of(from, span)?;
                        // Not numbered: a name that holds the number of globals made so far would make the
                        // global differ by how many were made before it.
                        let name = "array_literal".to_string();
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

                        image.relocs.push(ir::Reloc {
                            offset: view.data,
                            target: ir::RelocTarget::Global(global),
                            addend: 0,
                        });
                    }

                    return Ok(Operand::Const {
                        ty: to,
                        value: Value::Bytes(Arc::new(image)),
                        untyped: false,
                        origin: Origin::Computed,
                    });
                }

                let addr = self.address_of(f, op, span)?.1;
                // The same for an empty array that is not a literal.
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
                Conversion::View,
                TypeKind::Array {
                    kind: ArrayKind::Resizable,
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
            (Conversion::BorrowView, _) => {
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
            (Conversion::Decay, _) => {
                let (_, addr) = self.address_of(f, op, span)?;

                Ok(Operand::Value {
                    ty: to,
                    val: addr,
                })
            }
            (Conversion::StructSubtype, _) => {
                let offset = self.subtype_offset(from, to, span)?.unwrap();
                let (_, addr) = self.address_of(f, op, span)?;
                let field = f.b.ptr_offset(addr, offset);

                if self.under_aligned(from, offset, to, span)? {
                    self.mark_under_aligned(f, field);
                }

                Ok(Operand::Place {
                    ty: to,
                    addr: field,
                })
            }
            (Conversion::Deref | Conversion::ArgumentDeref, TypeKind::Pointer(inner)) => {
                let offset = if *inner == to {
                    0
                } else {
                    self.subtype_offset(*inner, to, span)?.unwrap()
                };
                let (_, v) = self.rvalue(f, op, span)?;
                let addr = f.b.ptr_offset(v, offset);

                if self.under_aligned(*inner, offset, to, span)? {
                    self.mark_under_aligned(f, addr);
                }

                Ok(Operand::Place {
                    ty: to,
                    addr,
                })
            }
            (Conversion::PointerMember, TypeKind::Pointer(inner)) => {
                // `*Wrapper` → its `#as` or `using` member's pointer value: load the member.
                let offset = self.subtype_offset(*inner, to, span)?.unwrap();
                let (_, v) = self.rvalue(f, op, span)?;
                let addr = f.b.ptr_offset(v, offset);

                if self.under_aligned(*inner, offset, to, span)? {
                    self.mark_under_aligned(f, addr);
                }

                Ok(Operand::Place {
                    ty: to,
                    addr,
                })
            }
            (Conversion::PointerMemberBase, TypeKind::Pointer(inner)) => {
                let target = self.ty.types.pointee(to).expect("a pointer target");
                // `*Wrapper` → a base of what its `#as` pointer member points to: load the
                // member, then move to the base inside the pointee.
                let (offset, member_ty, base) = self.as_pointer_member(*inner, target).unwrap();
                let (_, v) = self.rvalue(f, op, span)?;
                let addr = f.b.ptr_offset(v, offset);

                if self.under_aligned(*inner, offset, member_ty, span)? {
                    self.mark_under_aligned(f, addr);
                }

                let member = Operand::Place {
                    ty: member_ty,
                    addr,
                };
                let (_, pointee) = self.rvalue(f, member, span)?;

                Ok(Operand::Value {
                    ty: to,
                    val: f.b.ptr_offset(pointee, base),
                })
            }
            (Conversion::View | Conversion::PointerSubtype, TypeKind::Pointer(inner)) => {
                let target = self.ty.types.pointee(to).expect("a pointer target");
                // Unrelated pointee types have no `#as` or `using` path between them: the cast
                // keeps the address as it is.
                let offset = self.subtype_offset(*inner, target, span)?.unwrap_or(0);
                let (_, v) = self.rvalue(f, op, span)?;
                let val = f.b.ptr_offset(v, offset);

                f.lifetime_copy(val, v);
                Ok(Operand::Value {
                    ty: to,
                    val,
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
