//! Foreign calls involving a C `long double` wider than `f64` (`#jaic_type long_double`), which the Rust prototypes of `call_as` cannot express:
//!
//! - x86-64 System V returns an x87 `long double` in `st(0)`. Its arguments need nothing
//!   special (they are 16-byte aligned stack slots, which `Regs` lays out).
//! - `AArch64` Linux passes and returns binary128 in whole 128-bit `q` registers, of which
//!   `call_as` only sets the low 64 bits.
//!
//! Both use a small assembly sequence that loads the argument registers from a block, copies
//! the stack words, calls, and stores the result registers back into the block.
#![allow(unsafe_code)]

// One module per CPU, each with its own sequence.
#[cfg(target_arch = "x86_64")]
#[path = "wide/x87.rs"]
mod arch;
#[cfg(target_arch = "aarch64")]
#[path = "wide/vector.rs"]
mod arch;

pub(super) use self::arch::call;

/// Signatures the CPU modules' tests call with (none on Windows x64, which has no wider
/// `long double`).
#[cfg(all(test, not(all(windows, target_arch = "x86_64"))))]
mod tests {
    use crate::ir::{AggLayout, CAbi, Conv, Sig, Ty};

    fn wide_layout(ty: Ty) -> AggLayout {
        AggLayout {
            size: 16,
            align: 16,
            member_align: 16,
            fields: vec![(0, ty)],
        }
    }

    /// The IR signature of a C function `(params...) -> long double`, where `wide[i]` marks the
    /// `long double` parameters (passed by address in the IR).
    pub(super) fn sig(ty: Ty, wide: &[bool]) -> Sig {
        let mut params: Vec<Ty> = wide
            .iter()
            .map(|&w| {
                if w {
                    Ty::Ptr
                } else {
                    Ty::I64
                }
            })
            .collect();

        params.push(Ty::Ptr);
        let mut abi_params: Vec<Option<AggLayout>> =
            wide.iter().map(|&w| w.then(|| wide_layout(ty))).collect();

        abi_params.push(None);
        Sig {
            c_fixed: params.len() as u32,
            params,
            returns: Vec::new(),
            conv: Conv::C,
            c_varargs: false,
            c_abi: Some(Box::new(CAbi {
                params: abi_params,
                ret: Some(wide_layout(ty)),
                ret_indirect: false,
                ret_after_this: false,
                extend: Vec::new(),
                ret_extend: None,
            })),
        }
    }
}
