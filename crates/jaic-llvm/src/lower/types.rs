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
        crate::llvm_c::array_type(self.ctx.i8_type(), size).into()
    }

    /// Function type and parameter mapping for an IR signature.
    pub(super) fn lower_sig(&self, sig: &Sig) -> std::rc::Rc<Lowered<'ctx>> {
        if let Some(lowered) = self.sigs.borrow().get(sig) {
            return lowered.clone();
        }

        let lowered = std::rc::Rc::new(self.plan_sig(sig));

        self.sigs.borrow_mut().insert(sig.clone(), lowered.clone());
        lowered
    }

    /// [`Self::lower_sig`] without the cache: a signature is planned once per backend and each
    /// call through it reads the plan.
    fn plan_sig(&self, sig: &Sig) -> Lowered<'ctx> {
        let plan = abi::SigPlan::new(sig, self.arch, &self.layout);
        let mut llvm_params: Vec<BasicMetadataTypeEnum<'ctx>> = Vec::new();
        let mut attrs = Vec::new();
        let ret = match plan.ret {
            abi::RetPlan::Scalars(tys) => RetPlan::Scalars(tys),
            abi::RetPlan::Registers(layout, pieces) => RetPlan::Registers(layout, pieces),
            abi::RetPlan::Sret => {
                // The hidden result pointer is the first LLVM parameter, unless a Microsoft
                // C++ member function takes it after its object (placed below).
                if !plan.ret_after_this {
                    let size = sig
                        .c_abi
                        .as_deref()
                        .and_then(|c| c.ret.as_ref())
                        .map_or(0, |l| l.size);

                    attrs.push((0, ParamAttr::Sret(size)));

                    if abi::sret_is_inreg(self.arch, plan.forced_sret) {
                        attrs.push((0, ParamAttr::InReg));
                    }

                    llvm_params.push(self.ptr_ty().into());
                }

                RetPlan::Sret
            }
        };
        let after_this = plan.ret_after_this;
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

        // A target whose C ABI has the callee widen a narrow result: the caller reads the
        // whole register.
        if sig.conv == Conv::C
            && matches!(&ret, RetPlan::Scalars(tys) if matches!(tys.as_slice(), [Ty::I8 | Ty::I16 | Ty::I32]))
            && let Some(extend) = sig.c_abi.as_deref().and_then(|c| c.ret_extend)
        {
            attrs.push((RET_INDEX, extension_attr(extend)));
        }

        let mut params = Vec::new();
        // Variadic arguments are not part of the LLVM function type.
        let mut fixed = None;

        for (i, planned) in plan.params.into_iter().enumerate() {
            if after_this && i == 1 && matches!(ret, RetPlan::Sret) {
                sret_at = llvm_params.len() as u32;
                let size = sig
                    .c_abi
                    .as_deref()
                    .and_then(|c| c.ret.as_ref())
                    .map_or(0, |l| l.size);

                attrs.push((sret_at, ParamAttr::Sret(size)));

                // AArch64 passes an `sret` pointer in x8 unless it is `inreg`; after `this` it is an
                // ordinary argument (x1).
                if self.arch.is_aarch64() {
                    attrs.push((sret_at, ParamAttr::InReg));
                }

                llvm_params.push(self.ptr_ty().into());
            }

            if plan.variadic && i == plan.fixed {
                fixed = Some(llvm_params.len());
            }

            match planned {
                abi::ParamPlan::Dropped => params.push(ParamPlan::Dropped),
                abi::ParamPlan::Scalar(ty) => {
                    let extend = sig
                        .c_abi
                        .as_deref()
                        .and_then(|c| c.extend.get(i).copied().flatten());

                    if let Some(extend) = extend.filter(|_| sig.conv == Conv::C) {
                        attrs.push((llvm_params.len() as u32, extension_attr(extend)));
                    }

                    llvm_params.push(self.ll(ty).into());
                    params.push(ParamPlan::Scalar(ty));
                }
                abi::ParamPlan::Agg(layout, passing) => {
                    let array = passing.as_array(self.arch, plan.variadic);

                    // AAPCS64 on Linux: a float aggregate aligned to 16 starts at a multiple of 16
                    // on the stack, which its LLVM type alone does not say.
                    if let Passing::Registers(pieces) = &passing
                        && self.arch == abi::Arch::Aarch64
                        && !pieces.iter().all(|p| p.ty == PieceTy::I64)
                        && abi::aligns_stack_16(self.arch, self.target.is_apple(), &layout, pieces)
                    {
                        attrs.push((llvm_params.len() as u32, ParamAttr::AlignStack(16)));
                    }

                    match &passing {
                        Passing::Registers(pieces)
                            if abi::is_int_quad(
                                self.arch,
                                self.target.is_apple(),
                                &layout,
                                pieces,
                            ) =>
                        {
                            llvm_params.push(self.ctx.i128_type().into());
                            params.push(ParamPlan::AggQuad(layout));

                            continue;
                        }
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
                            // The i386 psABI places every aggregate at a multiple of 4, whatever
                            // its own alignment.
                            let align = if self.arch == abi::Arch::X86 {
                                4
                            } else {
                                layout.align.max(8)
                            };

                            attrs.push((
                                llvm_params.len() as u32,
                                ParamAttr::ByVal(layout.size, align),
                            ));
                            llvm_params.push(self.ptr_ty().into());
                        }
                        Passing::Indirect => llvm_params.push(self.ptr_ty().into()),
                    }

                    params.push(ParamPlan::Agg(layout, passing));
                }
            }
        }

        let fixed_params = &llvm_params[..fixed.unwrap_or(llvm_params.len())];
        let fn_ty = match &ret {
            RetPlan::Scalars(tys) => self.fn_type(self.ret_type(tys), fixed_params, sig.c_varargs),
            RetPlan::Registers(_, pieces) => {
                let tys: Vec<BasicTypeEnum> = pieces.iter().map(|p| self.piece_ty(p.ty)).collect();
                self.fn_type(self.ret_type_of(&tys), fixed_params, sig.c_varargs)
            }
            RetPlan::Sret => self.fn_type(None, fixed_params, sig.c_varargs),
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
                ParamAttr::ZeroExt | ParamAttr::SignExt => {
                    let name = if matches!(attr, ParamAttr::ZeroExt) {
                        "zeroext"
                    } else {
                        "signext"
                    };
                    let kind = Attribute::get_named_enum_kind_id(name);
                    let loc = if index == RET_INDEX {
                        AttributeLoc::Return
                    } else {
                        AttributeLoc::Param(index)
                    };

                    add(loc, self.ctx.create_enum_attribute(kind, 0));

                    continue;
                }
                ParamAttr::Sret(size) => ("sret", size, 0),
                ParamAttr::ByVal(size, align) => ("byval", size, align),
                ParamAttr::AlignStack(align) => {
                    let kind = Attribute::get_named_enum_kind_id("alignstack");

                    add(
                        AttributeLoc::Param(index),
                        self.ctx.create_enum_attribute(kind, align),
                    );

                    continue;
                }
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

/// The attribute that makes the backend widen a value of `extend`'s kind to a whole register.
fn extension_attr(extend: jaic::ir::Extend) -> ParamAttr {
    match extend {
        jaic::ir::Extend::Sign => ParamAttr::SignExt,
        jaic::ir::Extend::Zero => ParamAttr::ZeroExt,
    }
}
