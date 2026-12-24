//! How an IR signature crosses a C call, planned once.
//!
//! [`SigPlan::new`] applies the rules every backend shares: the result goes in register pieces
//! or through a hidden pointer, the out-pointer parameter of an aggregate result is dropped, a
//! by-value aggregate is classified (the variadic rules for a C-variadic signature) and counted
//! against the registers left. A backend maps the plan onto its own types and adds what is its
//! own: LLVM's attributes, Cranelift's padding for AAPCS64.
use super::{Arch, Passing, RegBudget, classify_arg, classify_ret, classify_vararg};
use super::{Piece, sret_takes_int_register};
use crate::ir::{AggLayout, Conv, Sig, Ty};
use crate::layout::DataLayout;

/// How the results come back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RetPlan {
    Scalars(Vec<Ty>),
    /// A C aggregate in register pieces, stored through the IR out-pointer.
    Registers(AggLayout, Vec<Piece>),
    /// A C aggregate through the hidden result pointer.
    Sret,
}

/// How one IR parameter crosses the call.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ParamPlan {
    Scalar(Ty),
    /// A by-value C aggregate (the IR passes a pointer to it) and how it really travels.
    Agg(AggLayout, Passing),
    /// The IR out-pointer of a C aggregate result: the hidden result pointer, or memory the
    /// result registers are stored to.
    Dropped,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SigPlan {
    pub ret: RetPlan,
    /// Per IR parameter, a call site's variadic arguments included.
    pub params: Vec<ParamPlan>,
    /// The index of the first variadic parameter (`params.len()` if the signature has none).
    pub fixed: usize,
    pub variadic: bool,
    /// `#cpp_return_type_is_non_pod`: the result goes through the hidden pointer whatever its
    /// size.
    pub forced_sret: bool,
    /// A Microsoft C++ member function takes the hidden pointer after its object.
    pub ret_after_this: bool,
}

impl SigPlan {
    /// The plan of `sig` on `arch`. A signature of another convention than C has no aggregates.
    pub fn new(sig: &Sig, arch: Arch, data: &DataLayout) -> SigPlan {
        let cabi = if sig.conv == Conv::C {
            sig.c_abi.as_deref()
        } else {
            None
        };
        let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
        let ret_after_this = cabi.is_some_and(|c| c.ret_after_this);
        let ret_agg = cabi.and_then(|c| c.ret.as_ref());
        let ret = match ret_agg {
            Some(layout) => match classify_ret(arch, layout, data).filter(|_| !forced_sret) {
                Some(pieces) => RetPlan::Registers(layout.clone(), pieces),
                None => RetPlan::Sret,
            },
            None => RetPlan::Scalars(sig.returns.clone()),
        };
        let mut budget = RegBudget::new(
            arch,
            matches!(ret, RetPlan::Sret)
                && (ret_after_this || sret_takes_int_register(arch, forced_sret)),
        );
        let fixed = if sig.c_varargs {
            sig.c_fixed as usize
        } else {
            sig.params.len()
        };
        let mut params = Vec::with_capacity(sig.params.len());

        for (i, &ty) in sig.params.iter().enumerate() {
            if ret_agg.is_some() && i == sig.out_index() {
                params.push(ParamPlan::Dropped);
                continue;
            }

            let Some(layout) = cabi.and_then(|c| c.params.get(i).cloned().flatten()) else {
                budget.scalar(ty);
                params.push(ParamPlan::Scalar(ty));

                continue;
            };
            let passing = if sig.c_varargs {
                classify_vararg(arch, &layout, data)
            } else {
                classify_arg(arch, &layout, data)
            };

            params.push(ParamPlan::Agg(layout, budget.aggregate(passing)));
        }

        SigPlan {
            ret,
            params,
            fixed,
            variadic: sig.c_varargs,
            forced_sret,
            ret_after_this,
        }
    }

    /// The first aggregate of this signature that `caps` leaves out, passed or returned in the
    /// pieces only an x87 or a binary128 register holds.
    pub fn gap(&self, caps: &crate::ir::Capabilities) -> Option<crate::ir::Gap> {
        use super::PieceTy;
        use crate::ir::Gap;

        let ret = match &self.ret {
            RetPlan::Registers(_, pieces) => pieces.as_slice(),
            _ => &[],
        };
        let params = self.params.iter().filter_map(|p| match p {
            ParamPlan::Agg(_, Passing::Registers(pieces)) => Some(pieces.iter()),
            _ => None,
        });

        std::iter::once(ret.iter())
            .chain(params)
            .flatten()
            .find_map(|piece| match piece.ty {
                PieceTy::X87 if !caps.x87_aggregates => Some(Gap::X87Aggregate),
                PieceTy::F128 if !caps.quad_aggregates => Some(Gap::QuadAggregate),
                _ => None,
            })
    }

    /// Whether parameter `i` is one of a C-variadic call's variadic arguments.
    pub fn is_variadic_arg(&self, i: usize) -> bool {
        self.variadic && i >= self.fixed
    }

    /// Whether any aggregate crosses by value, in either direction.
    pub fn has_aggregates(&self) -> bool {
        !matches!(self.ret, RetPlan::Scalars(_))
            || self.params.iter().any(|p| matches!(p, ParamPlan::Agg(..)))
    }
}

/// How a scalar variadic argument is widened for the call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VariadicScalar {
    /// As its own type.
    Own,
    /// Apple arm64 passes every variadic argument on the stack in 8 bytes: a float as a
    /// `float64`, anything else as an `int64`.
    Stack8,
    /// Microsoft x64 has a variadic callee read every argument from the general registers
    /// (spilled to the shadow space): a floating-point argument is its bits as an `int64`.
    FloatBitsInGpr,
}

pub fn variadic_scalar(arch: Arch, apple: bool) -> VariadicScalar {
    if apple && arch.is_aarch64() {
        VariadicScalar::Stack8
    } else if arch == Arch::Win64 {
        VariadicScalar::FloatBitsInGpr
    } else {
        VariadicScalar::Own
    }
}

/// Whether every variadic argument goes on the stack (Apple arm64).
pub fn variadic_on_stack(arch: Arch, apple: bool) -> bool {
    variadic_scalar(arch, apple) == VariadicScalar::Stack8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::CAbi;

    fn data() -> DataLayout {
        DataLayout::lp64_little()
    }

    fn agg(size: u64, field: Ty) -> AggLayout {
        let step = if field == Ty::F32 {
            4
        } else {
            8
        };

        AggLayout {
            size,
            align: 8.min(size.max(1)),
            member_align: 8.min(size.max(1)),
            fields: (0..size / step).map(|k| (k * step, field)).collect(),
        }
    }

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

    #[test]
    fn a_scalar_signature_plans_its_scalars() {
        let sig = Sig {
            params: vec![Ty::I32, Ty::F64],
            returns: vec![Ty::I64],
            conv: Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };
        let plan = SigPlan::new(&sig, Arch::X86_64, &data());

        assert_eq!(plan.ret, RetPlan::Scalars(vec![Ty::I64]));
        assert_eq!(
            plan.params,
            [ParamPlan::Scalar(Ty::I32), ParamPlan::Scalar(Ty::F64)]
        );
        assert!(!plan.has_aggregates());
    }

    /// A 16-byte result is two pieces in registers, and its out-pointer is dropped; a 24-byte one
    /// goes through the hidden pointer and takes an integer register from the parameters.
    #[test]
    fn an_aggregate_result_drops_the_out_pointer() {
        let small = SigPlan::new(
            &c_sig(&[None], Some(agg(16, Ty::I64))),
            Arch::X86_64,
            &data(),
        );

        assert!(matches!(&small.ret, RetPlan::Registers(_, p) if p.len() == 2));
        assert_eq!(small.params[1], ParamPlan::Dropped);
        assert!(small.has_aggregates());

        let large = SigPlan::new(
            &c_sig(&[None], Some(agg(24, Ty::I64))),
            Arch::X86_64,
            &data(),
        );

        assert_eq!(large.ret, RetPlan::Sret);
        assert_eq!(large.params[1], ParamPlan::Dropped);
    }

    /// System V counts the registers an aggregate would need: with five integer registers taken
    /// by scalars, a two-piece aggregate no longer fits and goes in memory, and a one-piece one after it
    /// still gets the last register.
    #[test]
    fn the_register_budget_moves_aggregates_to_memory() {
        let mut sig = c_sig(&[Some(agg(16, Ty::I64)), Some(agg(8, Ty::I64))], None);

        sig.params.splice(0..0, [Ty::I64; 5]);
        sig.c_abi
            .as_mut()
            .unwrap()
            .params
            .splice(0..0, std::iter::repeat_n(None, 5));

        let plan = SigPlan::new(&sig, Arch::X86_64, &data());

        assert_eq!(
            plan.params[5],
            ParamPlan::Agg(agg(16, Ty::I64), Passing::ByVal)
        );
        // The one that was sent to memory left the last register free.
        assert!(matches!(
            &plan.params[6],
            ParamPlan::Agg(_, Passing::Registers(p)) if p.len() == 1
        ));
    }

    /// The variadic arguments start at `c_fixed`, and aggregates among them use the variadic
    /// rules (Windows arm64 passes a float aggregate as integers).
    #[test]
    fn variadic_arguments_start_after_the_fixed_ones() {
        let mut sig = c_sig(&[None, Some(agg(16, Ty::F64))], None);

        sig.c_varargs = true;
        sig.c_fixed = 1;

        let plan = SigPlan::new(&sig, Arch::Win64Arm, &data());

        assert!(!plan.is_variadic_arg(0));
        assert!(plan.is_variadic_arg(1));
        assert!(matches!(
            &plan.params[1],
            ParamPlan::Agg(_, Passing::Registers(p)) if p.iter().all(|p| p.ty == super::super::PieceTy::I64)
        ));
    }

    #[test]
    fn a_forced_sret_ignores_the_size() {
        let mut sig = c_sig(&[], Some(agg(8, Ty::I64)));

        sig.c_abi.as_mut().unwrap().ret_indirect = true;

        let plan = SigPlan::new(&sig, Arch::X86_64, &data());

        assert_eq!(plan.ret, RetPlan::Sret);
        assert!(plan.forced_sret);
    }

    #[test]
    fn variadic_scalars_widen_by_target() {
        assert_eq!(variadic_scalar(Arch::Aarch64, true), VariadicScalar::Stack8);
        assert_eq!(variadic_scalar(Arch::Aarch64, false), VariadicScalar::Own);
        assert_eq!(
            variadic_scalar(Arch::Win64, false),
            VariadicScalar::FloatBitsInGpr
        );
        assert_eq!(variadic_scalar(Arch::X86_64, false), VariadicScalar::Own);
        assert!(variadic_on_stack(Arch::Aarch64, true));
        assert!(!variadic_on_stack(Arch::Win64, false));
    }
}
