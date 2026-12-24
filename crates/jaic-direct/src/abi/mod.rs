//! Calling conventions: where each argument and result of a signature goes.
//!
//! Phase 0 has scalar-only plans for the four conventions: integers and floats in registers in
//! order, then the stack. Aggregates, variadics, hidden pointers and the variants are the
//! work of part C1, which owns `abi/*` and `func/calls.rs` (see `crates/jaic-direct/src/lib.rs`).
use jaic::abi::{Arch, SigPlan};
use jaic::ir::{Sig, Ty};

use crate::reg::{PReg, RegSet};

mod aapcs64;
mod sysv;
mod wasm;
mod win64;

/// Where one argument or result lives at the call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArgLoc {
    Reg(PReg),
    /// Bytes from the stack pointer at the call instruction.
    Stack {
        offset: u32,
    },
}

/// A scalar piece of an aggregate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PieceTy {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    /// A binary128 `long double` in a 128-bit vector register (AAPCS64 outside Apple).
    F128,
}

/// A piece of an aggregate: its type and byte offset in the aggregate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece {
    pub ty: PieceTy,
    pub offset: u32,
}

/// How one IR argument is passed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ArgPlan {
    Scalar {
        ty: Ty,
        loc: ArgLoc,
    },
    /// A by-value aggregate in pieces; the IR argument is its address.
    Pieces(Vec<(Piece, ArgLoc)>),
    /// A by-value aggregate copied into the outgoing argument area.
    StackCopy {
        offset: u32,
        size: u32,
        align: u32,
    },
    /// A caller copy whose address is passed.
    Indirect {
        loc: ArgLoc,
        size: u32,
        align: u32,
    },
    /// The IR out-pointer of an aggregate result: not passed.
    Dropped,
}

/// How the results come back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RetPlan {
    /// Scalar results in registers, in order; results past `in_regs.len()` come back through `spill`.
    Scalars {
        in_regs: Vec<PReg>,
        spill: Option<ArgLoc>,
    },
    /// A C aggregate in register pieces, stored through the IR out-pointer.
    Pieces(Vec<(Piece, PReg)>),
    /// Through the hidden pointer, passed in `loc` and returned in `returned_in`.
    Sret {
        loc: ArgLoc,
        returned_in: Option<PReg>,
    },
    /// x87 `st(0)`: refused in the first version.
    X87,
}

/// The locations for one signature, for a call and for the callee's parameters.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CallPlan {
    pub args: Vec<ArgPlan>,
    pub ret: RetPlan,
    /// Outgoing argument bytes, including Win64's 32 bytes of home space, rounded to the stack
    /// alignment.
    pub stack_bytes: u32,
    /// System V variadic: `al` holds the number of vector registers used.
    pub vector_count_in_al: Option<u8>,
    /// Win64 variadic call: the arguments (by index) that are floats in an `xmm` register and
    /// are copied to the integer register named here as well, where a variadic callee reads them.
    pub float_copies: Vec<(usize, PReg)>,
    /// Registers a call destroys.
    pub clobbers: RegSet,
}

/// A calling convention.
pub trait CallConv: Sync {
    /// The locations for `sig`, both for a call and for the callee's parameters. `plan` is
    /// `jaic::abi::SigPlan::new(sig, arch, layout)`. For a `Conv::Jai` signature `plan` has no
    /// aggregates, and scalar results beyond the return registers get `RetPlan::Scalars::spill`.
    fn plan(&self, sig: &Sig, plan: &SigPlan) -> CallPlan;

    fn stack_align(&self) -> u32;
}

/// The convention of `arch`. `apple` selects the Apple arm64 variant.
pub fn call_conv(arch: Arch, apple: bool) -> &'static dyn CallConv {
    match arch {
        Arch::X86_64 => &sysv::SysV,
        Arch::Win64 => &win64::Win64,
        Arch::Aarch64 | Arch::Win64Arm => aapcs64::select(arch, apple),
        _ => &wasm::Wasm,
    }
}

/// Why a C call through `sig`, or a C procedure of it, is left to LLVM: a by-value argument
/// aligned above 16 bytes needs its copy, or its place on the stack, aligned as far, and the
/// frame aligns those to 16.
pub(crate) fn alignment_refusal(sig: &Sig) -> Option<String> {
    sig.c_abi
        .as_deref()?
        .params
        .iter()
        .flatten()
        .find(|layout| layout.align > 16)
        .map(|layout| format!("an argument aligned to {} bytes", layout.align))
}
