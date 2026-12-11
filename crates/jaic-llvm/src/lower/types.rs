//! LLVM types for IR types, signatures and their attributes.
use inkwell::AddressSpace;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::types::{
    AnyType, BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FloatType, FunctionType, PointerType,
};
use jaic::abi::{self, Passing, PieceTy};
use jaic::ir::{Conv, Sig, Ty, WideFloat};

use super::Backend;
use super::plan::{Lowered, ParamAttr, ParamPlan, RET_INDEX, RetPlan};

impl<'ctx> Backend<'ctx, '_> {
    /// The integer as wide as a pointer.
    pub(super) fn word_ty(&self) -> inkwell::types::IntType<'ctx> {
        match self.layout.pointer_size {
            2 => self.ctx.i16_type(),
            4 => self.ctx.i32_type(),
            _ => self.ctx.i64_type(),
        }
    }

    /// The address space functions live in where code and data are separate (AVR's program
    /// memory, `P1` in its data layout); `None` where they share one.
    pub(super) fn code_space(&self) -> Option<AddressSpace> {
        (self.arch == abi::Arch::Avr).then(|| AddressSpace::from(1u16))
    }

    /// A function's address as an ordinary pointer value, which is how the IR holds every
    /// procedure value. In a separate code space that is the same bits, cast across: the
    /// linker makes it a word address (`R_AVR_16_PM`), which is what `icall` jumps to.
    pub(super) fn code_addr(
        &self,
        f: inkwell::values::FunctionValue<'ctx>,
    ) -> inkwell::values::PointerValue<'ctx> {
        let address = f.as_global_value().as_pointer_value();

        match self.code_space() {
            Some(_) => address.const_address_space_cast(self.ptr_ty()),
            None => address,
        }
    }

    /// `ptr` as the callee of a call: a function sits in the code space, so an ordinary pointer
    /// is cast into it first.
    pub(super) fn callee(
        &self,
        ptr: inkwell::values::PointerValue<'ctx>,
    ) -> Result<inkwell::values::PointerValue<'ctx>, super::Error> {
        match self.code_space() {
            Some(space) if ptr.get_type().get_address_space() != space => Ok(self
                .builder
                .build_address_space_cast(ptr, self.ctx.ptr_type(space), "")?),
            _ => Ok(ptr),
        }
    }

    pub(super) fn ptr_ty(&self) -> PointerType<'ctx> {
        self.ctx.ptr_type(AddressSpace::default())
    }

    pub(super) fn ll(&self, ty: Ty) -> BasicTypeEnum<'ctx> {
        match ty {
            Ty::I8 => self.ctx.i8_type().into(),
            Ty::I16 => self.ctx.i16_type().into(),
            Ty::I32 => self.ctx.i32_type().into(),
            Ty::I64 => self.ctx.i64_type().into(),
            Ty::F32 => self.ctx.f32_type().into(),
            Ty::F64 => self.ctx.f64_type().into(),
            Ty::Ptr => self.ptr_ty().into(),
            Ty::F80 => self.ctx.x86_f80_type().into(),
            Ty::F128 => self.ctx.f128_type().into(),
        }
    }

    /// The LLVM type of a `long double` format.
    pub(super) fn wide_ty(&self, fmt: WideFloat) -> FloatType<'ctx> {
        match fmt {
            WideFloat::X87 => self.ctx.x86_f80_type(),
            WideFloat::Binary128 | WideFloat::LongBinary128 => self.ctx.f128_type(),
            WideFloat::Binary16 => self.ctx.f16_type(),
        }
    }

    pub(super) fn piece_ty(&self, ty: PieceTy) -> BasicTypeEnum<'ctx> {
        match ty {
            PieceTy::I64 => self.ctx.i64_type().into(),
            PieceTy::F32 => self.ctx.f32_type().into(),
            PieceTy::F64 => self.ctx.f64_type().into(),
            PieceTy::V2F32 => self.ctx.f32_type().vec_type(2).into(),
            PieceTy::X87 => self.ctx.x86_f80_type().into(),
            PieceTy::F128 => self.ctx.f128_type().into(),
            PieceTy::Int(bytes) => self
                .ctx
                .custom_width_int_type(std::num::NonZeroU32::new(u32::from(bytes) * 8).unwrap())
                .expect("an integer of 8 to 64 bits")
                .into(),
        }
    }

    pub(super) fn bytes_ty(&self, size: u64) -> BasicTypeEnum<'ctx> {
        self.ctx.i8_type().array_type(size as u32).into()
    }

    /// Function type and parameter mapping for an IR signature.
    pub(super) fn lower_sig(&self, sig: &Sig) -> Lowered<'ctx> {
        let cabi = if sig.conv == Conv::C {
            sig.c_abi.as_deref()
        } else {
            None
        };
        let ret_agg = cabi.and_then(|c| c.ret.clone());
        let mut llvm_params: Vec<BasicMetadataTypeEnum<'ctx>> = Vec::new();
        let mut attrs = Vec::new();
        // `#cpp_return_type_is_non_pod`: C++ returns a class with a non-trivial copy or
        // destructor through the hidden result pointer, however small it is.
        let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
        // A Microsoft C++ member function takes the result pointer after its object, as an
        // ordinary second argument.
        let after_this = cabi.is_some_and(|c| c.ret_after_this);
        let ret = match &ret_agg {
            Some(layout) => {
                if let Some(pieces) =
                    abi::classify_ret(self.arch, layout, &self.layout).filter(|_| !forced_sret)
                {
                    RetPlan::Registers(layout.clone(), pieces)
                } else {
                    if !after_this {
                        attrs.push((0, ParamAttr::Sret(layout.size)));

                        if abi::sret_is_inreg(self.arch, forced_sret) {
                            attrs.push((0, ParamAttr::InReg));
                        }

                        llvm_params.push(self.ptr_ty().into());
                    }

                    RetPlan::Sret
                }
            }
            None if self.results_in_memory(&sig.returns) => {
                llvm_params.push(self.ptr_ty().into());
                RetPlan::Memory(sig.returns.clone())
            }
            None => RetPlan::Scalars(sig.returns.clone()),
        };
        let mut sret_at = 0;

        // FastISel on AArch64 hands any function whose result is a bare `i8` or `i16` to the
        // slow instruction selector. Both sides of a Jai-convention call are ours, so the
        // callee can promise the extension. C results are left alone: a C callee need not
        // extend, and the attribute would let the caller assume it did.
        if sig.conv == Conv::Jai
            && self.arch.is_aarch64()
            && matches!(&ret, RetPlan::Scalars(tys) if matches!(tys.as_slice(), [Ty::I8 | Ty::I16]))
        {
            attrs.push((RET_INDEX, ParamAttr::ZeroExt));
        }

        let mut params = Vec::new();
        let mut budget = abi::RegBudget::new(
            self.arch,
            matches!(ret, RetPlan::Memory(_))
                || matches!(ret, RetPlan::Sret)
                    && (after_this || abi::sret_takes_int_register(self.arch, forced_sret)),
        );
        // Variadic arguments are not part of the LLVM function type.
        let mut fixed = None;

        for (i, &ty) in sig.params.iter().enumerate() {
            if after_this && i == 1 && matches!(ret, RetPlan::Sret) {
                sret_at = llvm_params.len() as u32;
                let size = ret_agg.as_ref().map_or(0, |l| l.size);

                attrs.push((sret_at, ParamAttr::Sret(size)));

                // AArch64 passes an `sret` pointer in x8 unless it is `inreg`; after `this` it is an
                // ordinary argument (x1).
                if self.arch.is_aarch64() {
                    attrs.push((sret_at, ParamAttr::InReg));
                }

                llvm_params.push(self.ptr_ty().into());
            }

            if sig.c_varargs && i == sig.c_fixed as usize {
                fixed = Some(llvm_params.len());
            }

            if ret_agg.is_some() && i == sig.out_index() {
                params.push(ParamPlan::Dropped);
                continue;
            }

            let layout = cabi.and_then(|c| c.params.get(i).cloned().flatten());

            if let Some(layout) = layout {
                let passing = if sig.c_varargs {
                    abi::classify_vararg(self.arch, &layout, &self.layout)
                } else {
                    abi::classify_arg(self.arch, &layout, &self.layout)
                };
                let passing = budget.aggregate(passing);
                let array = passing.as_array(self.arch, sig.c_varargs);

                match &passing {
                    Passing::Registers(pieces) if array => {
                        let elem = self.piece_ty(pieces[0].ty);

                        llvm_params.push(elem.array_type(pieces.len() as u32).into());
                        params.push(ParamPlan::AggArray(layout, pieces.clone()));

                        continue;
                    }
                    Passing::Registers(pieces) => {
                        for p in pieces {
                            llvm_params.push(self.piece_ty(p.ty).into());
                        }
                    }
                    Passing::ByVal => {
                        attrs.push((
                            llvm_params.len() as u32,
                            ParamAttr::ByVal(layout.size, layout.align.max(8)),
                        ));
                        llvm_params.push(self.ptr_ty().into());
                    }
                    Passing::Indirect => llvm_params.push(self.ptr_ty().into()),
                }

                params.push(ParamPlan::Agg(layout, passing));
            } else {
                budget.scalar(ty);
                llvm_params.push(self.ll(ty).into());
                params.push(ParamPlan::Scalar(ty));
            }
        }

        let fixed_params = &llvm_params[..fixed.unwrap_or(llvm_params.len())];
        let fn_ty = match &ret {
            RetPlan::Scalars(tys) => self.fn_type(self.ret_type(tys), fixed_params, sig.c_varargs),
            RetPlan::Registers(_, pieces) => {
                let tys: Vec<BasicTypeEnum> = pieces.iter().map(|p| self.piece_ty(p.ty)).collect();
                self.fn_type(self.ret_type_of(&tys), fixed_params, sig.c_varargs)
            }
            RetPlan::Sret | RetPlan::Memory(_) => self.fn_type(None, fixed_params, sig.c_varargs),
        };

        Lowered {
            fn_ty,
            params,
            ret,
            attrs,
            sret_at,
        }
    }

    pub(super) fn fn_type(
        &self,
        ret: Option<BasicTypeEnum<'ctx>>,
        params: &[BasicMetadataTypeEnum<'ctx>],
        varargs: bool,
    ) -> FunctionType<'ctx> {
        match ret {
            Some(t) => t.fn_type(params, varargs),
            None => self.ctx.void_type().fn_type(params, varargs),
        }
    }

    /// Whether a function's scalar `results` are more than the object writer returns in registers
    /// (`tpde::result_registers`; LLVM returns any number). One result always fits; `long double`
    /// results among several never do.
    fn results_in_memory(&self, results: &[Ty]) -> bool {
        if self.writer != jaic_native::ObjectWriter::Tpde || results.len() < 2 {
            return false;
        }

        let limit = crate::tpde::result_registers(self.target);

        let float = results
            .iter()
            .filter(|t| matches!(t, Ty::F32 | Ty::F64))
            .count();
        let wide = results.iter().any(|t| matches!(t, Ty::F80 | Ty::F128));

        wide || float > limit.float || results.len() - float > limit.int
    }

    /// The struct a [`RetPlan::Memory`] callee stores its results in.
    pub(super) fn results_struct(&self, tys: &[Ty]) -> inkwell::types::StructType<'ctx> {
        let fields: Vec<BasicTypeEnum> = tys.iter().map(|&t| self.ll(t)).collect();

        self.ctx.struct_type(&fields, false)
    }

    fn ret_type(&self, tys: &[Ty]) -> Option<BasicTypeEnum<'ctx>> {
        let tys: Vec<BasicTypeEnum> = tys.iter().map(|&t| self.ll(t)).collect();
        self.ret_type_of(&tys)
    }

    fn ret_type_of(&self, tys: &[BasicTypeEnum<'ctx>]) -> Option<BasicTypeEnum<'ctx>> {
        match tys {
            [] => None,
            [one] => Some(*one),
            many => Some(self.ctx.struct_type(many, false).into()),
        }
    }

    pub(super) fn apply_attrs(
        &self,
        lowered: &Lowered<'ctx>,
        mut add: impl FnMut(AttributeLoc, Attribute),
    ) {
        for &(index, attr) in &lowered.attrs {
            let (name, size, align) = match attr {
                ParamAttr::ZeroExt => {
                    let kind = Attribute::get_named_enum_kind_id("zeroext");

                    add(
                        AttributeLoc::Return,
                        self.ctx.create_enum_attribute(kind, 0),
                    );

                    continue;
                }
                ParamAttr::Sret(size) => ("sret", size, 0),
                ParamAttr::ByVal(size, align) => ("byval", size, align),
                ParamAttr::InReg => {
                    let kind = Attribute::get_named_enum_kind_id("inreg");

                    add(
                        AttributeLoc::Param(index),
                        self.ctx.create_enum_attribute(kind, 0),
                    );

                    continue;
                }
            };
            let kind = Attribute::get_named_enum_kind_id(name);
            let ty = self.bytes_ty(size).as_any_type_enum();

            add(
                AttributeLoc::Param(index),
                self.ctx.create_type_attribute(kind, ty),
            );

            if align > 0 {
                let kind = Attribute::get_named_enum_kind_id("align");

                add(
                    AttributeLoc::Param(index),
                    self.ctx.create_enum_attribute(kind, align),
                );
            }
        }
    }
}
