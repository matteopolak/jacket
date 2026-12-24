//! IR signatures as Cranelift signatures: the C ABI for by-value aggregates and variadic calls.
//!
//! The classification is `jaic::abi`'s, shared with the LLVM backend. What LLVM's own lowering
//! does after it (an `AArch64` aggregate that does not fit in the registers left goes wholly on
//! the stack, Apple's variadic arguments always go on the stack) is done here by consuming the
//! registers with padding arguments, which is what the ABIs do to the following arguments too.
//!
//! Microsoft x64 needs nothing of the kind: an aggregate of 1, 2, 4 or 8 bytes is one integer
//! piece and any other is the address of a caller copy (`jaic::abi`), Cranelift's
//! `WindowsFastcall` assigns registers by position and reserves the 32-byte shadow space, and
//! returns the hidden result pointer in `rax`. A variadic `float` argument goes in the general
//! register of its position, where the callee's `va_arg` reads it.
use cranelift_codegen::ir::{self, AbiParam, ArgumentPurpose, types};
use cranelift_codegen::isa::CallConv;
use jaic::abi::{self, Arch, Passing, Piece, PieceTy};
use jaic::ir::{AggLayout, Sig, Ty};

use super::{R, clif_ty, unsupported};

/// How one IR parameter crosses the call.
#[derive(Clone, Debug)]
pub(crate) enum ParamPlan {
    Scalar,
    /// A by-value C aggregate in register-sized pieces (one Cranelift parameter each); the IR
    /// passes a pointer to it.
    Pieces(AggLayout, Vec<Piece>),
    /// A by-value C aggregate copied to the argument area (`byval`, x86-64).
    ByVal,
    /// A by-value C aggregate passed as the address of a caller copy.
    Indirect(AggLayout),
    /// The IR out-pointer of a C aggregate result: the hidden result pointer, or memory the
    /// result registers are stored to.
    Dropped,
}

/// How the results come back.
#[derive(Clone, Debug)]
pub(crate) enum RetPlan {
    Scalars(Vec<Ty>),
    /// A C aggregate returned in register pieces, stored through the IR out-pointer.
    Pieces(AggLayout, Vec<Piece>),
    /// A C aggregate returned through the hidden result pointer, the first parameter.
    Sret,
}

/// One Cranelift parameter, in order.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AbiArg {
    /// The hidden result pointer.
    Sret,
    /// A value that only consumes a register (zero when calling, ignored when called).
    Pad(ir::Type),
    /// IR parameter `ir`, or piece `piece` of the aggregate it points to.
    Param {
        ir: usize,
        piece: Option<usize>,
    },
}

pub(crate) struct Lowered {
    pub(crate) sig: ir::Signature,
    /// Per IR parameter (a call site's variadic arguments included).
    pub(crate) params: Vec<ParamPlan>,
    pub(crate) ret: RetPlan,
    /// What each Cranelift parameter is.
    pub(crate) args: Vec<AbiArg>,
}

/// The Cranelift type of a register piece.
fn piece_ty(ty: PieceTy) -> R<ir::Type> {
    Ok(match ty {
        PieceTy::I64 => types::I64,
        PieceTy::F32 => types::F32,
        PieceTy::F64 => types::F64,
        // Two packed floats share the low 64 bits of one SSE register: an 8-byte load of the
        // pair into it is what a `double` would be.
        PieceTy::V2F32 => types::F64,
        // `SigPlan::gap` refuses these before a signature is lowered.
        PieceTy::X87 | PieceTy::F128 => {
            return Err(unsupported("`long double` pieces in C aggregates"));
        }
        PieceTy::Int(_) => return Err(unsupported("this target's aggregate passing")),
    })
}

/// Argument registers left while an `AArch64` parameter list is laid out (AAPCS64 NGRN, NSRN).
#[derive(Default)]
struct Aapcs {
    ints: u32,
    floats: u32,
    /// Bytes of stack argument area used so far.
    stack: u32,
}

const AAPCS_REGS: u32 = 8;

/// Lays out one signature's Cranelift parameters.
struct Builder<'a> {
    arch: Arch,
    apple: bool,
    params: &'a mut Vec<AbiParam>,
    args: &'a mut Vec<AbiArg>,
    aapcs: Aapcs,
}

impl Builder<'_> {
    fn push(&mut self, ty: ir::Type, arg: AbiArg) {
        if self.arch.is_aarch64() {
            let used = if ty.is_float() {
                &mut self.aapcs.floats
            } else {
                &mut self.aapcs.ints
            };

            *used += 1;

            // Past the registers: an 8-byte stack slot, which Apple packs to the value's size.
            if *used > AAPCS_REGS {
                let size = if self.apple {
                    ty.bytes()
                } else {
                    8
                };

                self.aapcs.stack = self.aapcs.stack.next_multiple_of(size) + size;
            }
        }

        self.params.push(AbiParam::new(ty));
        self.args.push(arg);
    }

    /// A pad in the stack area when an aggregate going there starts at a multiple of 16
    /// ([`abi::aligns_stack_16`]); the class `floats` names must have no registers left.
    fn align_stack(&mut self, layout: &AggLayout, pieces: &[Piece], floats: bool) {
        if abi::aligns_stack_16(self.arch, self.apple, layout, pieces)
            && !self.aapcs.stack.next_multiple_of(8).is_multiple_of(16)
        {
            let ty = if floats {
                types::F64
            } else {
                types::I64
            };

            self.push(ty, AbiArg::Pad(ty));
        }
    }

    /// Use up the integer registers left (`floats`: the floating-point ones).
    fn exhaust(&mut self, floats: bool) {
        let (used, ty) = if floats {
            (self.aapcs.floats, types::F64)
        } else {
            (self.aapcs.ints, types::I64)
        };

        for _ in used..AAPCS_REGS {
            self.push(ty, AbiArg::Pad(ty));
        }
    }

    /// An aggregate in `pieces` on `AArch64`: in registers when all of them fit (a 16-byte
    /// aligned one starts at an even register), otherwise all on the stack, and the registers of
    /// its class are used up so that later arguments go on the stack too (AAPCS64 C.10-C.13).
    fn aarch64_pieces(&mut self, ir: usize, layout: &AggLayout, pieces: &[Piece]) -> R<()> {
        let floats = pieces
            .iter()
            .all(|p| matches!(p.ty, PieceTy::F32 | PieceTy::F64));
        let needed = pieces.len() as u32;
        let used = if floats {
            self.aapcs.floats
        } else {
            self.aapcs.ints
        };
        let mut start = used;

        // Apple's arm64 keeps the next register, odd or not.
        if !self.apple && abi::is_int_quad(self.arch, self.apple, layout, pieces) && start % 2 == 1
        {
            start += 1;
        }

        if start + needed > AAPCS_REGS {
            self.exhaust(floats);

            self.align_stack(layout, pieces, floats);

            // On the stack the aggregate is its memory image in 8-byte units; Apple packs
            // `float`s as 4 bytes, as the image has them, but elsewhere each would take 8.
            if !self.apple
                && pieces.iter().any(|p| p.ty == PieceTy::F32)
                && self.aapcs.ints < AAPCS_REGS
            {
                return Err(unsupported(
                    "a C aggregate of `float32`s passed on the stack while integer registers are free",
                ));
            }
        } else if start > used {
            self.push(types::I64, AbiArg::Pad(types::I64));
        }

        for (k, p) in pieces.iter().enumerate() {
            self.push(
                piece_ty(p.ty)?,
                AbiArg::Param {
                    ir,
                    piece: Some(k),
                },
            );
        }

        Ok(())
    }
}

/// The Cranelift signature of an IR signature for `call_conv` (the platform's C convention, which
/// Jai-convention procedures use too: both sides of those calls are this backend's).
pub(crate) fn lower_sig(
    sig: &Sig,
    arch: Arch,
    apple: bool,
    call_conv: CallConv,
    data: &jaic::layout::DataLayout,
) -> R<Lowered> {
    let plan = abi::SigPlan::new(sig, arch, data);

    if let Some(gap) = plan.gap(&crate::capabilities(arch)) {
        return Err(unsupported(gap.describe()));
    }

    if plan.ret_after_this {
        return Err(unsupported("Microsoft C++ member function results"));
    }

    let widen = abi::variadic_scalar(arch, apple);
    let mut out = ir::Signature::new(call_conv);
    let mut args = Vec::new();
    let ret = match plan.ret {
        abi::RetPlan::Scalars(tys) => RetPlan::Scalars(tys),
        abi::RetPlan::Registers(layout, pieces) => RetPlan::Pieces(layout, pieces),
        abi::RetPlan::Sret => {
            out.params
                .push(AbiParam::special(types::I64, ArgumentPurpose::StructReturn));
            args.push(AbiArg::Sret);
            RetPlan::Sret
        }
    };

    match &ret {
        RetPlan::Scalars(tys) => {
            for &ty in tys {
                out.returns.push(AbiParam::new(clif_ty(ty)?));
            }
        }
        RetPlan::Pieces(_, pieces) => {
            for p in pieces {
                out.returns.push(AbiParam::new(piece_ty(p.ty)?));
            }
        }
        RetPlan::Sret => {}
    }

    let mut params = Vec::new();
    let mut b = Builder {
        arch,
        apple,
        params: &mut out.params,
        args: &mut args,
        aapcs: Aapcs::default(),
    };

    let (fixed, is_variadic) = (plan.fixed, plan.variadic);

    for (i, planned) in plan.params.into_iter().enumerate() {
        let variadic = is_variadic && i >= fixed;

        if variadic && i == fixed && abi::variadic_on_stack(arch, apple) {
            // Apple arm64 passes every variadic argument on the stack, each in 8 bytes.
            b.exhaust(false);
            b.exhaust(true);
        }

        let (layout, passing) = match planned {
            abi::ParamPlan::Dropped => {
                params.push(ParamPlan::Dropped);
                continue;
            }
            abi::ParamPlan::Scalar(ty) => {
                let mut cty = clif_ty(ty)?;

                if variadic {
                    cty = match (widen, cty.is_float()) {
                        (abi::VariadicScalar::Stack8, true) => types::F64,
                        (abi::VariadicScalar::Stack8, false) => types::I64,
                        (abi::VariadicScalar::FloatBitsInGpr, true) => types::I64,
                        _ => cty,
                    };
                }

                b.push(
                    cty,
                    AbiArg::Param {
                        ir: i,
                        piece: None,
                    },
                );
                params.push(ParamPlan::Scalar);

                continue;
            }
            abi::ParamPlan::Agg(layout, passing) => (layout, passing),
        };

        match passing {
            Passing::Registers(memory) if variadic && abi::variadic_on_stack(arch, apple) => {
                b.align_stack(&layout, &memory, false);

                // On the stack: the aggregate's memory image in 8-byte units.
                let pieces: Vec<Piece> = (0..layout.size.div_ceil(8))
                    .map(|k| Piece {
                        offset: k * 8,
                        ty: PieceTy::I64,
                    })
                    .collect();

                for k in 0..pieces.len() {
                    b.push(
                        types::I64,
                        AbiArg::Param {
                            ir: i,
                            piece: Some(k),
                        },
                    );
                }

                params.push(ParamPlan::Pieces(layout, pieces));
            }
            Passing::Registers(pieces) => {
                if arch.is_aarch64() {
                    b.aarch64_pieces(i, &layout, &pieces)?;
                } else {
                    for (k, p) in pieces.iter().enumerate() {
                        b.push(
                            piece_ty(p.ty)?,
                            AbiArg::Param {
                                ir: i,
                                piece: Some(k),
                            },
                        );
                    }
                }

                params.push(ParamPlan::Pieces(layout, pieces));
            }
            Passing::ByVal => {
                if layout.align > 8 {
                    return Err(unsupported(
                        "a C aggregate aligned to more than 8 bytes passed by value on the stack",
                    ));
                }

                let size = layout.size.next_multiple_of(8);
                let size = u32::try_from(size)
                    .map_err(|_| unsupported("a C aggregate this large passed by value"))?;

                b.params.push(AbiParam::special(
                    types::I64,
                    ArgumentPurpose::StructArgument(size),
                ));
                b.args.push(AbiArg::Param {
                    ir: i,
                    piece: None,
                });
                params.push(ParamPlan::ByVal);
            }
            Passing::Indirect => {
                b.push(
                    types::I64,
                    AbiArg::Param {
                        ir: i,
                        piece: None,
                    },
                );
                params.push(ParamPlan::Indirect(layout));
            }
        }
    }

    Ok(Lowered {
        sig: out,
        params,
        ret,
        args,
    })
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::ir::{ArgumentPurpose, types};
    use cranelift_codegen::isa::CallConv;
    use jaic::abi::Arch;
    use jaic::ir::{AggLayout, CAbi, Conv, Sig, Ty};

    use super::{ParamPlan, RetPlan, lower_sig};

    fn agg(size: u64) -> AggLayout {
        AggLayout {
            size,
            align: size.clamp(1, 8),
            member_align: size.clamp(1, 8),
            fields: (0..size / 4).map(|k| (4 * k, Ty::F32)).collect(),
        }
    }

    /// A C signature taking `params` (`None`: a pointer) and, with `ret`, returning that
    /// aggregate through the IR's last parameter.
    fn c_sig(params: &[Option<AggLayout>], ret: Option<AggLayout>) -> Sig {
        let mut abi_params = params.to_vec();

        if ret.is_some() {
            abi_params.push(None);
        }

        Sig {
            params: vec![Ty::Ptr; abi_params.len()],
            returns: Vec::new(),
            conv: Conv::C,
            c_varargs: false,
            c_fixed: 0,
            c_abi: Some(Box::new(CAbi {
                params: abi_params,
                ret,
                ret_indirect: false,
                ret_after_this: false,
                extend: Vec::new(),
                ret_extend: None,
            })),
        }
    }

    fn win64(sig: &Sig) -> super::Lowered {
        let data = "x86_64-pc-windows-msvc"
            .parse::<jaic::target::Target>()
            .unwrap()
            .data_layout();

        lower_sig(sig, Arch::Win64, false, CallConv::WindowsFastcall, &data).unwrap()
    }

    /// Microsoft x64: 1, 2, 4 and 8 bytes go in one general register, even all floats; 3, 12 and
    /// 16 bytes go by reference to a caller copy.
    #[test]
    fn microsoft_x64_passes_small_power_of_two_aggregates_in_one_register() {
        let sig = c_sig(
            &[Some(agg(4)), Some(agg(8)), Some(agg(12)), Some(agg(16))],
            None,
        );
        let l = win64(&sig);

        assert!(matches!(&l.params[0], ParamPlan::Pieces(_, p) if p.len() == 1));
        assert!(matches!(&l.params[1], ParamPlan::Pieces(_, p) if p.len() == 1));
        assert!(matches!(l.params[2], ParamPlan::Indirect(_)));
        assert!(matches!(l.params[3], ParamPlan::Indirect(_)));
        assert_eq!(l.sig.call_conv, CallConv::WindowsFastcall);
        assert!(l.sig.params.iter().all(|p| p.value_type == types::I64));
        assert_eq!(l.sig.params.len(), 4);

        let odd = win64(&c_sig(
            &[Some(AggLayout {
                size: 3,
                align: 1,
                member_align: 1,
                fields: vec![(0, Ty::I8), (1, Ty::I8), (2, Ty::I8)],
            })],
            None,
        ));

        assert!(matches!(odd.params[0], ParamPlan::Indirect(_)));
    }

    /// A result of 8 bytes comes back in `rax`; a larger one through the hidden pointer, which is
    /// the first parameter.
    #[test]
    fn microsoft_x64_returns_larger_aggregates_through_the_hidden_pointer() {
        let small = win64(&c_sig(&[], Some(agg(8))));

        assert!(matches!(&small.ret, RetPlan::Pieces(_, p) if p.len() == 1));
        assert_eq!(small.sig.returns.len(), 1);
        assert_eq!(small.sig.returns[0].value_type, types::I64);

        let large = win64(&c_sig(&[Some(agg(4))], Some(agg(16))));

        assert!(matches!(large.ret, RetPlan::Sret));
        assert_eq!(large.sig.params[0].purpose, ArgumentPurpose::StructReturn);
        assert!(large.sig.returns.is_empty());
        assert!(matches!(large.params[1], ParamPlan::Dropped));
    }

    /// A variadic `float64` is passed in the general register of its position.
    #[test]
    fn microsoft_x64_passes_variadic_floats_as_integers() {
        let sig = Sig {
            params: vec![Ty::Ptr, Ty::F64, Ty::I32],
            returns: vec![Ty::I32],
            conv: Conv::C,
            c_varargs: true,
            c_fixed: 1,
            c_abi: None,
        };
        let l = win64(&sig);
        let tys: Vec<_> = l.sig.params.iter().map(|p| p.value_type).collect();

        assert_eq!(tys, [types::I64, types::I64, types::I32]);

        let fixed = win64(&Sig {
            c_varargs: false,
            ..sig
        });

        assert_eq!(fixed.sig.params[1].value_type, types::F64);
    }

    /// Apple arm64 passes every variadic argument on the stack in 8 bytes: the registers are
    /// used up first with padding, then a narrow integer is an `int64` and a float a `float64`.
    #[test]
    fn apple_arm64_widens_variadic_scalars_after_exhausting_registers() {
        let sig = Sig {
            params: vec![Ty::Ptr, Ty::I32, Ty::F32],
            returns: vec![Ty::I32],
            conv: Conv::C,
            c_varargs: true,
            c_fixed: 1,
            c_abi: None,
        };
        let data = "aarch64-apple-darwin"
            .parse::<jaic::target::Target>()
            .unwrap()
            .data_layout();
        let l = lower_sig(&sig, Arch::Aarch64, true, CallConv::AppleAarch64, &data).unwrap();
        let tys: Vec<_> = l.sig.params.iter().map(|p| p.value_type).collect();

        // The pointer, 7 integer paddings, 8 float paddings, then the widened extras.
        assert_eq!(tys.len(), 1 + 7 + 8 + 2);
        assert_eq!(tys[tys.len() - 2], types::I64);
        assert_eq!(tys[tys.len() - 1], types::F64);
    }

    fn long_double_struct(ty: Ty, members: u64) -> AggLayout {
        AggLayout {
            size: members * 16,
            align: 16,
            member_align: 16,
            fields: (0..members).map(|k| (16 * k, ty)).collect(),
        }
    }

    /// A `long double`, or a struct holding only one, returns in `st(0)` and goes on the stack
    /// 16-byte aligned: the capability names it, and it is refused whole.
    #[test]
    fn an_x87_struct_is_a_named_gap_on_x86_64() {
        let sig = c_sig(&[None], Some(long_double_struct(Ty::F80, 1)));
        let data = "x86_64-unknown-linux-gnu"
            .parse::<jaic::target::Target>()
            .unwrap()
            .data_layout();
        let caps = crate::capabilities(Arch::X86_64);

        assert_eq!(
            jaic::abi::SigPlan::new(&sig, Arch::X86_64, &data).gap(&caps),
            Some(jaic::ir::Gap::X87Aggregate)
        );
        assert!(
            jaic::abi::SigPlan::new(&sig, Arch::X86_64, &data)
                .gap(&jaic::ir::Capabilities::ALL)
                .is_none()
        );
        let err = lower_sig(&sig, Arch::X86_64, false, CallConv::SystemV, &data)
            .err()
            .expect("refused")
            .to_string();

        assert!(
            err.contains("`long double`, or a struct holding only one"),
            "{err}"
        );
    }

    /// An `AArch64` struct of binary128 `long double`s travels in vector registers.
    #[test]
    fn a_quad_struct_is_a_named_gap_on_aarch64() {
        let sig = c_sig(&[Some(long_double_struct(Ty::F128, 2))], None);
        let data = "aarch64-unknown-linux-gnu"
            .parse::<jaic::target::Target>()
            .unwrap()
            .data_layout();
        let caps = crate::capabilities(Arch::Aarch64);

        assert_eq!(
            jaic::abi::SigPlan::new(&sig, Arch::Aarch64, &data).gap(&caps),
            Some(jaic::ir::Gap::QuadAggregate)
        );
        let err = lower_sig(&sig, Arch::Aarch64, false, CallConv::SystemV, &data)
            .err()
            .expect("refused")
            .to_string();

        assert!(err.contains("binary128"), "{err}");
    }

    /// What `abi.rs` does not cover is refused, so that LLVM builds it.
    #[test]
    fn microsoft_cxx_member_results_stay_unsupported() {
        let mut sig = c_sig(&[None], Some(agg(16)));

        sig.c_abi.as_mut().unwrap().ret_after_this = true;
        let data = jaic::target::Target::host().data_layout();

        assert!(matches!(
            lower_sig(&sig, Arch::Win64, false, CallConv::WindowsFastcall, &data),
            Err(crate::Error::Unsupported { .. })
        ));
    }
}
