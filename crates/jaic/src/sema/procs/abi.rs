//! IR signatures and aggregate layouts for procedures.
use crate::diagnostics::Code;
use crate::ir::{Conv, Sig, Ty};
use crate::sema::{Compiler, Result, Span, TypeId, err, ir};
use crate::target::{TargetCpu, TargetOs};
use crate::types::{ArrayKind, TypeKind};

/// The result registers a procedure's results have not taken yet (`Compiler::result_registers`).
pub struct ResultRegisters {
    integers: u8,
    floats: u8,
}

impl Compiler {
    /// Lowered IR signature for a procedure type.
    pub fn ir_sig(&mut self, ty: TypeId, span: Span) -> Result<Sig> {
        let TypeKind::Proc(p) = self.ty.types.kind(ty).clone() else {
            return err(
                Code::InternalError,
                span,
                format!("{} is not a procedure type", self.ty.types.name(ty)),
            );
        };
        let count = p.params.len() + usize::from(!p.no_context);
        let mut params = Vec::with_capacity(count);

        if !p.no_context {
            params.push(Ty::Ptr);
        }

        let mut c_abi = ir::CAbi::default();

        c_abi.params.reserve_exact(count);
        c_abi.extend.reserve_exact(count);

        // Targets whose C ABI has the caller widen a narrow integer argument need to know how.
        let extends = p.c_call && self.options.cpu.caller_extends_integers(self.options.os());

        if !p.no_context {
            c_abi.params.push(None);
            c_abi.extend.push(None);
        }

        for &t in &p.params {
            // Aggregates have no scalar type: they are passed by address.
            params.push(self.ir_ty(t).unwrap_or(Ty::Ptr));
            c_abi.params.push(if p.c_call && self.is_memory_type(t) {
                Some(self.agg_layout(t, span)?)
            } else {
                None
            });
            c_abi.extend.push(if extends {
                self.integer_extension(t)
            } else {
                None
            });
        }

        if extends && let [t] = p.returns.as_slice() {
            c_abi.ret_extend = self.integer_extension(*t);
        }

        let returns = self.ir_returns(&p.returns);
        let mut free = self.result_registers();

        for (i, &t) in p.returns.iter().enumerate() {
            if self.result_in_memory(&mut free, t) {
                params.push(Ty::Ptr);

                if p.c_call && i == 0 && self.is_memory_type(t) {
                    c_abi.ret = Some(self.agg_layout(t, span)?);
                    // MSVC returns a member function's struct through a pointer after `this`,
                    // whatever its size.
                    c_abi.ret_after_this =
                        p.cpp_method && self.options.msvc() && !p.params.is_empty();
                    c_abi.ret_indirect = p.non_pod_return || c_abi.ret_after_this;
                }

                c_abi.params.push(None);
                c_abi.extend.push(None);
            }
        }

        let needs_abi = p.c_call
            && (c_abi.has_aggregates()
                || c_abi.ret_extend.is_some()
                || c_abi.extend.iter().any(Option::is_some));
        let c_fixed = params.len() as u32;

        Ok(Sig {
            params,
            returns,
            conv: if p.c_call {
                Conv::C
            } else {
                Conv::Jai
            },
            c_varargs: p.c_varargs,
            c_fixed,
            c_abi: needs_abi.then(|| Box::new(c_abi)),
        })
    }

    /// How a C call widens a value of `ty` to a whole register: by sign for a signed integer,
    /// with zeros for an unsigned one, a `bool` or an enum's integer, and `None` for a 64-bit
    /// or non-integer type.
    pub fn integer_extension(&self, ty: TypeId) -> Option<ir::Extend> {
        match self.ty.types.kind(ty) {
            TypeKind::Bool => Some(ir::Extend::Zero),
            TypeKind::Int {
                bits,
                signed,
            } if *bits < 64 => Some(if *signed {
                ir::Extend::Sign
            } else {
                ir::Extend::Zero
            }),
            TypeKind::Enum(e) => self.integer_extension(self.ty.types.enum_info(*e).base),
            TypeKind::Distinct(d) => {
                self.integer_extension(self.ty.types.distincts[d.0 as usize].base)
            }
            _ => None,
        }
    }

    /// The register classes of the results `returns` of a procedure: those not written through
    /// memory ([`Self::result_in_memory`]), less any `void` one, which takes no register.
    pub fn ir_returns(&self, returns: &[TypeId]) -> Vec<Ty> {
        let mut free = self.result_registers();

        returns
            .iter()
            .filter(|&&t| !self.result_in_memory(&mut free, t))
            .filter_map(|&t| self.ir_ty(t))
            .collect()
    }

    /// The result registers that all native backends agree on, none taken yet: what
    /// [`Self::result_in_memory`] hands out to a procedure's results in order.
    ///
    /// ```ignore
    /// let mut free = self.result_registers();
    ///
    /// for &t in returns {
    ///     if self.result_in_memory(&mut free, t) {
    ///         // Pass an out-pointer.
    ///     }
    /// }
    /// ```
    ///
    /// Past them, LLVM, Cranelift and the direct backend each place results differently, so
    /// code from one could not call a procedure from another (a hot-loaded library, a thunk of
    /// the interpreter). All of them return two integers or pointers and two floats in the same
    /// registers; on Microsoft x64, Cranelift has one float register.
    pub fn result_registers(&self) -> ResultRegisters {
        let windows_x64 =
            self.options.os() == TargetOs::Windows && self.options.cpu() == TargetCpu::X64;

        ResultRegisters {
            integers: 2,
            floats: if windows_x64 {
                1
            } else {
                2
            },
        }
    }

    /// Whether the next result, of type `t`, is written through an out-pointer parameter: every
    /// aggregate, and every scalar once `free` has no register of its class left.
    pub fn result_in_memory(&self, free: &mut ResultRegisters, t: TypeId) -> bool {
        let left = match self.ir_ty(t) {
            Some(Ty::F32 | Ty::F64) => &mut free.floats,
            Some(_) => &mut free.integers,
            None => return t != TypeId::VOID,
        };

        if *left == 0 {
            return true;
        }

        *left -= 1;
        false
    }

    /// Flattened scalar layout of an aggregate for C ABI classification.
    pub fn agg_layout(&mut self, ty: TypeId, span: Span) -> Result<ir::AggLayout> {
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let member_align = self.member_align(ty, align);
        let mut fields = Vec::new();

        self.flatten_fields(ty, 0, &mut fields, span)?;
        // Members placed over each other (`Vector2`'s `component: [2] float` over `x, y`) are one
        // set of bytes: classifying each view as a field of its own turns a two-float
        // aggregate into four and loses the register class C expects.
        let mut seen = Vec::new();

        fields.retain(|field| {
            let new = !seen.contains(field);

            seen.push(*field);
            new
        });
        Ok(ir::AggLayout {
            size,
            align,
            member_align,
            fields,
        })
    }

    /// The largest alignment of the members of `ty`, or `align` when it is not a struct.
    fn member_align(&self, ty: TypeId, align: u64) -> u64 {
        match self.ty.types.kind(self.ty.types.repr(ty)) {
            &TypeKind::Struct(s) if self.ty.types.wide_int(ty).is_none() => {
                let fields = &self.ty.types.struct_info(s).fields;

                fields.iter().map(|f| f.align).max().unwrap_or(1)
            }
            _ => align,
        }
    }

    fn flatten_fields(
        &mut self,
        ty: TypeId,
        base: u64,
        out: &mut Vec<(u64, Ty)>,
        span: Span,
    ) -> Result<()> {
        if let Some(t) = self.ir_ty(ty).or_else(|| self.ty.wide_abi_class(ty)) {
            out.push((base, t));
            return Ok(());
        }

        if let TypeKind::WideFloat(crate::wide_float::WideFloat::Binary16) =
            self.ty.types.kind(self.ty.types.repr(ty))
        {
            return err(
                Code::UnsupportedOperation,
                span,
                "a float16 cannot be passed to or from C by value; pass a pointer to it",
            );
        }

        // `__int128` is classified as two 64-bit integers, aligned to 16 (the type's own
        // alignment, which the aggregate's layout carries).
        if self.ty.types.wide_int(ty).is_some() {
            out.push((base, Ty::I64));
            out.push((base + 8, Ty::I64));

            return Ok(());
        }

        match self.ty.types.kind(ty).clone() {
            TypeKind::Struct(s) => {
                self.layout_struct(s, span)?;
                let fields = self.ty.types.struct_info(s).fields.clone();

                for field in fields.iter() {
                    self.flatten_fields(field.ty, base + field.offset, out, span)?;
                }
            }
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } => {
                let size = self.size_of(elem, span)?;

                for i in 0..n {
                    self.flatten_fields(elem, base + i * size, out, span)?;
                }
            }
            TypeKind::String
            | TypeKind::Array {
                kind: ArrayKind::View,
                ..
            } => {
                let view = self.ty.types.builtins().view;

                out.push((base + view.count, Ty::I64));
                out.push((base + view.data, Ty::Ptr));
            }
            TypeKind::Any => {
                let any = self.ty.types.builtins().any;

                out.push((base + any.type_, Ty::Ptr));
                out.push((base + any.value_pointer, Ty::Ptr));
            }
            TypeKind::Array {
                kind: ArrayKind::Resizable,
                ..
            } => {
                let array = self.ty.types.builtins().resizable;
                let proc_pointer = self.options.layout().ptr_bytes();

                out.push((base + array.count, Ty::I64));
                out.push((base + array.data, Ty::Ptr));
                out.push((base + array.allocated, Ty::I64));
                out.push((base + array.allocator, Ty::Ptr));
                out.push((base + array.allocator + proc_pointer, Ty::Ptr));
            }
            _ => {}
        }

        Ok(())
    }
}
