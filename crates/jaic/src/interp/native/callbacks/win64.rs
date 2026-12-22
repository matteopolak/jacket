//! `#c_call` callbacks under the Microsoft x64 convention (Windows on x64).
//!
//! Arguments are positional: argument `n < 4` is in RCX/RDX/R8/R9 or, if it is floating point,
//! in XMM`n`, and the rest are on the stack above a 32-byte home area. The stubs' entry
//! (`stubs.rs`) spills the integer registers to the home area, which makes one array of slots.
//! A result is an integer or an aggregate of 1, 2, 4 or 8 bytes in RAX, a float in XMM0, or
//! anything else through the hidden pointer, also returned in RAX.
use super::Frame;
use super::Reenter;
use crate::abi::{self, Arch, Passing};
use crate::interp::Trap;
use crate::interp::native::jai;
use crate::interp::native::{read_bytes, write_bytes};
use crate::ir::{FuncId, Sig, Ty};
use crate::layout::DataLayout;

/// Run `func` with the arguments the C caller passed, and leave the result in `frame`.
pub(super) fn c_callback(
    reenter: &mut Reenter<'_>,
    func: FuncId,
    sig: &Sig,
    frame: &mut Frame,
) -> Result<(), Trap> {
    let (slots, xmm) = (frame.stack, frame.floats);
    let incoming = Incoming {
        // SAFETY: the caller passed every slot the signature has.
        slot: |i| unsafe { slots.add(i).read() },
        xmm: move |i: usize| xmm[i],
    };
    let [rax, xmm0] = invoke(reenter, func, sig, &incoming)?;

    frame.out_ints[0] = rax;
    frame.out_floats[0] = xmm0;
    Ok(())
}

struct Incoming<S, X> {
    slot: S,
    xmm: X,
}

impl<S: Fn(usize) -> u64, X: Fn(usize) -> u64> Incoming<S, X> {
    /// The scalar in position `i`: an XMM register for the first four floats.
    fn scalar(&self, i: usize, ty: Ty) -> u64 {
        if !ty.is_float() {
            return jai::narrow(ty, (self.slot)(i));
        }

        jai::narrow(
            ty,
            if i < 4 {
                (self.xmm)(i)
            } else {
                (self.slot)(i)
            },
        )
    }
}

/// Run `func` with the arguments the C caller passed; returns the words for RAX and XMM0.
fn invoke<S: Fn(usize) -> u64, X: Fn(usize) -> u64>(
    reenter: &mut Reenter<'_>,
    func: FuncId,
    sig: &Sig,
    incoming: &Incoming<S, X>,
) -> Result<[u64; 2], Trap> {
    let cabi = sig.c_abi.as_deref();
    let ret_layout = cabi.and_then(|c| c.ret.as_ref());
    let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
    let in_rax = ret_layout
        .filter(|_| !forced_sret)
        .is_some_and(|l| abi::classify_ret(Arch::Win64, l, &DataLayout::host()).is_some());
    let sret = ret_layout.is_some() && !in_rax;
    // The hidden result pointer takes the first slot, or for a C++ member function the one
    // after its object.
    let out_slot = usize::from(cabi.is_some_and(|c| c.ret_after_this));
    let mut position = 0;
    // By-value aggregates in a slot are rebuilt in memory; the IR passes their addresses.
    let mut buffers: Vec<Vec<u64>> = Vec::new();
    let mut args = Vec::with_capacity(sig.params.len());
    let count = sig.params.len() - ret_layout.is_some() as usize;

    for (i, &param) in sig.params[..count].iter().enumerate() {
        if sret && position == out_slot {
            position += 1;
        }

        let Some(layout) = cabi.and_then(|c| c.params.get(i)).and_then(Option::as_ref) else {
            args.push(incoming.scalar(position, param));
            position += 1;

            continue;
        };
        let mut buffer = vec![0u64; layout.size.div_ceil(8).max(1) as usize];

        match abi::classify_arg(Arch::Win64, layout, &DataLayout::host()) {
            // An empty struct takes no slot.
            Passing::Registers(pieces) if pieces.is_empty() => {}
            Passing::Registers(_) => {
                let value = (incoming.slot)(position);

                position += 1;
                // SAFETY: the buffer holds `layout.size` (at most 8) bytes.
                unsafe { write_bytes(buffer.as_mut_ptr() as u64, value, layout.size) };
            }
            // The caller's copy, passed by address.
            Passing::Indirect | Passing::ByVal => {
                args.push((incoming.slot)(position));
                position += 1;

                continue;
            }
        }

        args.push(buffer.as_ptr() as u64);
        buffers.push(buffer);
    }

    let Some(layout) = ret_layout else {
        let value = reenter(func, &args)?.first().copied().unwrap_or(0);
        // The caller reads RAX or XMM0 according to its own declaration; fill both.
        return Ok([value, value]);
    };
    let mut result = vec![0u64; layout.size.div_ceil(8).max(1) as usize];
    let base = result.as_mut_ptr() as u64;

    args.push(base);
    reenter(func, &args)?;
    drop(buffers);

    if sret {
        let out = (incoming.slot)(out_slot);

        // SAFETY: the caller's result buffer holds `layout.size` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(base as *const u8, out as *mut u8, layout.size as usize);
        };

        return Ok([out, 0]);
    }

    // SAFETY: `result` holds `layout.size` (at most 8) bytes.
    Ok([unsafe { read_bytes(base, layout.size) }, 0])
}
