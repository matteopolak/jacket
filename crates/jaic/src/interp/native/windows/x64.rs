//! The Microsoft x64 calling convention.
//!
//! Arguments occupy positional 8-byte slots: the first four in RCX/RDX/R8/R9 or, for
//! floating-point ones, XMM0-XMM3; the rest on the stack. Calls go through a C-variadic
//! prototype whose variadic doubles the caller places in both the XMM and the integer
//! register of their slot, so the callee finds each of the first four arguments wherever its
//! own signature reads it. Only the first slot is a fixed parameter: two prototypes cover it
//! (integer or float). Aggregates follow `abi::classify_arg(Arch::Win64)`: 1, 2, 4 or 8 bytes
//! in one slot, anything else as a pointer to a copy; non-register results come back through
//! a hidden pointer in the first slot.
use super::super::{read_bytes, write_bytes};
use crate::abi::{self, Arch, Passing};
use crate::interp::Rets;
use crate::interp::word_or_zero;
use crate::ir::{Sig, Ty};
use crate::layout::DataLayout;

/// Positional argument slots the prototype passes: four register slots and 20 stack slots.
const SLOTS: usize = 24;

/// Call `addr` with `slots`, reading the result as `R` (`u64` from RAX, `f64` from XMM0).
///
/// SAFETY: `addr` is a C function whose parameters fit `slots` positionally.
unsafe fn call_slots<R>(addr: u64, slots: &[u64; SLOTS], first_float: bool) -> R {
    let f = |i: usize| f64::from_bits(slots[i]);
    let [
        _,
        _,
        _,
        _,
        s4,
        s5,
        s6,
        s7,
        s8,
        s9,
        s10,
        s11,
        s12,
        s13,
        s14,
        s15,
        s16,
        s17,
        s18,
        s19,
        s20,
        s21,
        s22,
        s23,
    ] = *slots;

    if first_float {
        type Proto<R> = unsafe extern "C" fn(f64, ...) -> R;
        // SAFETY: `addr` is a function with this variadic prototype; the callee's declared C
        // signature matches the slots.
        let p: Proto<R> = unsafe { std::mem::transmute::<usize, Proto<R>>(addr as usize) };

        // SAFETY: the callee's declared C signature matches these slots.
        unsafe {
            p(
                f(0),
                f(1),
                f(2),
                f(3),
                s4,
                s5,
                s6,
                s7,
                s8,
                s9,
                s10,
                s11,
                s12,
                s13,
                s14,
                s15,
                s16,
                s17,
                s18,
                s19,
                s20,
                s21,
                s22,
                s23,
            )
        }
    } else {
        type Proto<R> = unsafe extern "C" fn(u64, ...) -> R;
        // SAFETY: `addr` is a function with this variadic prototype; the callee's declared C
        // signature matches the slots.
        let p: Proto<R> = unsafe { std::mem::transmute::<usize, Proto<R>>(addr as usize) };

        // SAFETY: the callee's declared C signature matches these slots.
        unsafe {
            p(
                slots[0],
                f(1),
                f(2),
                f(3),
                s4,
                s5,
                s6,
                s7,
                s8,
                s9,
                s10,
                s11,
                s12,
                s13,
                s14,
                s15,
                s16,
                s17,
                s18,
                s19,
                s20,
                s21,
                s22,
                s23,
            )
        }
    }
}

/// `super::call_with` for the Microsoft x64 convention.
pub(in crate::interp::native) fn call(addr: u64, args: &[u64], sig: &Sig) -> Result<Rets, String> {
    let cabi = sig.c_abi.as_deref();
    let ret_layout = cabi.and_then(|c| c.ret.as_ref());
    let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
    let ret_pieces = ret_layout
        .filter(|_| !forced_sret)
        .and_then(|l| abi::classify_ret(Arch::Win64, l, &DataLayout::host()));
    let out_index = ret_layout.map(|_| sig.out_index());
    let out_ptr = out_index.map_or(0, |i| word_or_zero(args, i));
    let mut slots: Vec<u64> = Vec::new();
    let mut first_float = false;
    // The hidden result pointer is the first argument, or the second for a C++ member
    // function (after its object).
    let after_this = cabi.is_some_and(|c| c.ret_after_this);

    if ret_layout.is_some() && ret_pieces.is_none() && !after_this {
        slots.push(out_ptr);
    }

    // Copies of aggregates passed by reference; alive until the call returns.
    let mut copies: Vec<Vec<u64>> = Vec::new();

    for (i, &a) in args.iter().enumerate() {
        if Some(i) == out_index {
            continue;
        }

        let layout = cabi.and_then(|c| c.params.get(i)).and_then(Option::as_ref);
        let Some(layout) = layout else {
            let ty = sig.params.get(i).copied().unwrap_or(Ty::I64);

            if slots.is_empty() && ty.is_float() {
                first_float = true;
            }

            slots.push(a);

            continue;
        };

        match abi::classify_arg(Arch::Win64, layout, &DataLayout::host()) {
            Passing::Registers(pieces) if pieces.is_empty() => {}
            // SAFETY: `a` points at the aggregate, `layout.size` (<= 8) bytes long.
            Passing::Registers(_) => slots.push(unsafe { read_bytes(a, layout.size) }),
            Passing::Indirect | Passing::ByVal => {
                let mut copy = vec![0u64; layout.size.div_ceil(8) as usize];

                // SAFETY: `a` points at the aggregate; the copy is at least as long.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        a as *const u8,
                        copy.as_mut_ptr().cast::<u8>(),
                        layout.size as usize,
                    );
                };
                slots.push(copy.as_ptr() as u64);
                copies.push(copy);
            }
        }
    }

    if after_this && ret_layout.is_some() {
        slots.insert(slots.len().min(1), out_ptr);
    }

    if slots.len() > SLOTS {
        return Err(format!(
            "foreign call has too many arguments: the interpreter passes at most {SLOTS}"
        ));
    }

    let mut padded = [0u64; SLOTS];

    padded[..slots.len()].copy_from_slice(&slots);
    let result = match (ret_layout, ret_pieces) {
        (Some(_), None) => {
            // SAFETY: the callee's declared C signature matches these slots.
            unsafe { call_slots::<u64>(addr, &padded, first_float) };
            Rets::default()
        }
        (Some(layout), Some(pieces)) => {
            // SAFETY: the callee's declared C signature matches these slots.
            let value = unsafe { call_slots::<u64>(addr, &padded, first_float) };

            if !pieces.is_empty() {
                // SAFETY: the out-pointer addresses `layout.size` writable bytes.
                unsafe { write_bytes(out_ptr, value, layout.size) };
            }

            Rets::default()
        }
        (None, _) => match sig.returns.first().copied() {
            Some(t) if t.is_float() => {
                // SAFETY: the callee's declared C signature matches these slots.
                let bits = unsafe { call_slots::<f64>(addr, &padded, first_float) }.to_bits();

                Rets::one(if t == Ty::F32 {
                    bits & 0xffff_ffff
                } else {
                    bits
                })
            }
            Some(t) => {
                // SAFETY: the callee's declared C signature matches these slots.
                let r = unsafe { call_slots::<u64>(addr, &padded, first_float) };

                Rets::one(match t {
                    Ty::I8 => r & 0xff,
                    Ty::I16 => r & 0xffff,
                    Ty::I32 => r & 0xffff_ffff,
                    _ => r,
                })
            }
            None => {
                // SAFETY: the callee's declared C signature matches these slots.
                unsafe { call_slots::<u64>(addr, &padded, first_float) };
                Rets::default()
            }
        },
    };

    drop(copies);
    Ok(result)
}
