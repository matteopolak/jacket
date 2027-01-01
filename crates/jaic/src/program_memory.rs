//! Loads, stores and copies of the interpreted program's memory.
//!
//! The interpreter runs programs the way the CPU would: a program pointer is a host address
//! (after `AddressMap::host`), and a load or store through it touches that host memory with no
//! bounds check, so a program that writes through a wild pointer corrupts or faults as its native
//! build would. The fault reaches the interpreter's crash handler, which turns it into a trap.
//!
//! Every raw access to that memory lives here, behind [`ProgramMemory`]. Making one is `unsafe`:
//! whoever makes it vouches for the addresses passed to its methods. After that the methods are
//! safe to call, and the rest of the interpreter needs no `unsafe` for program memory.
//!
//! The module has no other state and calls no foreign code, so its tests and the
//! `program_memory` fuzz target run it over a plain buffer, under Miri as well.
//!
//! ```
//! use jaic::ir::Ty;
//! use jaic::program_memory::{HostAddr, ProgramMemory};
//!
//! let mut buffer = [0u8; 16];
//! let base = HostAddr(buffer.as_mut_ptr().expose_provenance() as u64);
//! // SAFETY: every address below lies inside `buffer`, which outlives `memory`.
//! let memory = unsafe { ProgramMemory::new() };
//!
//! memory.store(Ty::I32, base + 4, 0x0403_0201);
//! memory.copy(base, base + 4, 4);
//! assert_eq!(memory.load(Ty::I32, base), 0x0403_0201);
//! ```
#![allow(unsafe_code)]

use std::cmp::Ordering;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64};

use crate::ir::Ty;
use crate::layout::Endian;

/// An address in the memory of the machine the interpreter runs on. A program's address is a
/// plain word, as the program computes it; only `interp::AddressMap` turns one into the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct HostAddr(pub u64);

/// The address `bytes` further on, wrapping like the program's own arithmetic.
impl std::ops::Add<u64> for HostAddr {
    type Output = HostAddr;

    #[inline(always)]
    fn add(self, bytes: u64) -> HostAddr {
        HostAddr(self.0.wrapping_add(bytes))
    }
}

/// The right to read and write program memory at host addresses.
///
/// It holds nothing; it only proves that its maker accepted the contract of [`ProgramMemory::new`].
#[derive(Clone, Copy, Debug)]
pub struct ProgramMemory {
    _vouched: (),
}

/// A host address for a read of program memory.
#[inline(always)]
fn src(at: HostAddr) -> *const u8 {
    std::ptr::with_exposed_provenance(at.0 as usize)
}

/// A host address for a write of program memory.
#[inline(always)]
fn dst(at: HostAddr) -> *mut u8 {
    std::ptr::with_exposed_provenance_mut(at.0 as usize)
}

impl ProgramMemory {
    /// Program memory access.
    ///
    /// # Safety
    ///
    /// Every address passed to the result's methods, for every byte the method touches, is
    /// memory the running program may access that way, as its native build could: it is
    /// mapped, its allocation (if Rust made it) is exposed (`expose_provenance`) and live, and
    /// no Rust reference to it is in use. An address that breaks this faults, and the fault must
    /// reach the interpreter's crash handler, as it does for every thread running interpreted
    /// code. The interpreter makes one for the program it runs; tests make one over a buffer.
    #[inline(always)]
    pub const unsafe fn new() -> Self {
        ProgramMemory {
            _vouched: (),
        }
    }

    /// Program memory access for the crate's tests.
    ///
    /// The tests that use it pass only addresses of their own live buffers and mappings.
    #[cfg(test)]
    pub(crate) const fn for_tests() -> Self {
        ProgramMemory {
            _vouched: (),
        }
    }

    /// The `ty` at `at`, zero-extended to 64 bits, in host byte order. A float comes back as its
    /// bits.
    ///
    /// Panics for `F80` and `F128`, which never live in a register.
    #[inline(always)]
    pub fn load(self, ty: Ty, at: HostAddr) -> u64 {
        let p = src(at);

        // SAFETY: `new`'s caller vouched for `at..at + ty`'s size; the reads are unaligned.
        unsafe {
            match ty {
                Ty::I8 => u64::from(p.read()),
                Ty::I16 => u64::from(p.cast::<u16>().read_unaligned()),
                Ty::I32 | Ty::F32 => u64::from(p.cast::<u32>().read_unaligned()),
                Ty::I64 | Ty::F64 | Ty::Ptr => p.cast::<u64>().read_unaligned(),
                Ty::F80 | Ty::F128 => unreachable!("wide floats are never loaded into registers"),
            }
        }
    }

    /// Stores the low bytes of `v` as a `ty` at `at`, in host byte order.
    ///
    /// Panics for `F80` and `F128`, which never live in a register.
    #[inline(always)]
    pub fn store(self, ty: Ty, at: HostAddr, v: u64) {
        let p = dst(at);

        // SAFETY: as for `load`; the writes are unaligned.
        unsafe {
            match ty {
                Ty::I8 => p.write(v as u8),
                Ty::I16 => p.cast::<u16>().write_unaligned(v as u16),
                Ty::I32 | Ty::F32 => p.cast::<u32>().write_unaligned(v as u32),
                Ty::I64 | Ty::F64 | Ty::Ptr => p.cast::<u64>().write_unaligned(v),
                Ty::F80 | Ty::F128 => unreachable!("wide floats are never stored from registers"),
            }
        }
    }

    /// The `size`-byte unsigned integer at `at` in byte order `order`; `size` is 1 to 8.
    #[inline]
    pub fn read_uint(self, at: HostAddr, size: usize, order: Endian) -> u64 {
        let big = order == Endian::Big;

        match size {
            1 => self.load(Ty::I8, at),
            2 => {
                let v = self.load(Ty::I16, at) as u16;

                u64::from(if big {
                    u16::from_be(v)
                } else {
                    u16::from_le(v)
                })
            }
            4 => {
                let v = self.load(Ty::I32, at) as u32;

                u64::from(if big {
                    u32::from_be(v)
                } else {
                    u32::from_le(v)
                })
            }
            8 => {
                let v = self.load(Ty::I64, at);

                if big {
                    u64::from_be(v)
                } else {
                    u64::from_le(v)
                }
            }
            _ => {
                let mut bytes = [0; 8];
                let bytes = &mut bytes[..size];

                self.read(at, bytes);
                let fold = |acc: u64, b: &u8| acc << 8 | u64::from(*b);

                match order {
                    Endian::Little => bytes.iter().rev().fold(0, fold),
                    Endian::Big => bytes.iter().fold(0, fold),
                }
            }
        }
    }

    /// Stores the low `size` bytes of `value` at `at` in byte order `order`; `size` is 1 to 8.
    #[inline]
    pub fn write_uint(self, at: HostAddr, size: usize, order: Endian, value: u64) {
        let big = order == Endian::Big;

        match size {
            1 => self.store(Ty::I8, at, value),
            2 => {
                let v = value as u16;

                self.store(
                    Ty::I16,
                    at,
                    u64::from(if big {
                        v.to_be()
                    } else {
                        v.to_le()
                    }),
                );
            }
            4 => {
                let v = value as u32;

                self.store(
                    Ty::I32,
                    at,
                    u64::from(if big {
                        v.to_be()
                    } else {
                        v.to_le()
                    }),
                );
            }
            8 => self.store(
                Ty::I64,
                at,
                if big {
                    value.to_be()
                } else {
                    value.to_le()
                },
            ),
            _ => {
                let mut bytes = [0; 8];
                let bytes = &mut bytes[..size];

                for (i, byte) in bytes.iter_mut().enumerate() {
                    let place = if big {
                        size - 1 - i
                    } else {
                        i
                    };

                    *byte = (value >> (8 * place)) as u8;
                }

                self.write(at, bytes);
            }
        }
    }

    /// Copies the `out.len()` bytes at `at` into `out`.
    #[inline]
    pub fn read(self, at: HostAddr, out: &mut [u8]) {
        if out.is_empty() {
            // An empty range may start at a null address, which a copy must not be given.
            return;
        }

        // SAFETY: as for `load`. `out` is Rust memory, which `new`'s caller promised is not
        // program memory in use, so the two cannot overlap.
        unsafe { std::ptr::copy_nonoverlapping(src(at), out.as_mut_ptr(), out.len()) };
    }

    /// A copy of the `len` bytes at `at`.
    pub fn read_vec(self, at: HostAddr, len: usize) -> Vec<u8> {
        let mut out = vec![0; len];

        self.read(at, &mut out);
        out
    }

    /// Stores `bytes` at `at`.
    #[inline]
    pub fn write(self, at: HostAddr, bytes: &[u8]) {
        if bytes.is_empty() {
            // As in `read`.
            return;
        }

        // SAFETY: as for `read`.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst(at), bytes.len()) };
    }

    /// Stores `units` at `at` in host byte order, which need not be aligned for `T`.
    pub fn write_units<T: Unit>(self, at: HostAddr, units: &[T]) {
        if units.is_empty() {
            // As in `read`.
            return;
        }

        // SAFETY: as for `read`; a `Unit` has no padding, so all its bytes are initialized.
        unsafe {
            std::ptr::copy_nonoverlapping(
                units.as_ptr().cast::<u8>(),
                dst(at),
                std::mem::size_of_val(units),
            );
        }
    }

    /// Copies `len` bytes from `from` to `to`; the ranges may overlap. Copies of 4, 8 and 16
    /// bytes, which most are, skip the library call.
    #[inline(always)]
    pub fn copy(self, to: HostAddr, from: HostAddr, len: usize) {
        let (d, s) = (dst(to), src(from));

        // SAFETY: as for `load`, for both ranges. Each fixed-size path reads all of the source
        // before it writes, so overlap is harmless; `ptr::copy` handles it otherwise.
        unsafe {
            match len {
                8 => d
                    .cast::<u64>()
                    .write_unaligned(s.cast::<u64>().read_unaligned()),
                16 => d
                    .cast::<[u64; 2]>()
                    .write_unaligned(s.cast::<[u64; 2]>().read_unaligned()),
                4 => d
                    .cast::<u32>()
                    .write_unaligned(s.cast::<u32>().read_unaligned()),
                // An empty range may start at a null address, which a copy must not be given.
                0 => {}
                _ => std::ptr::copy(s, d, len),
            }
        }
    }

    /// Sets the `len` bytes at `at` to `byte`. Small zeroings skip the library call.
    #[inline(always)]
    pub fn fill(self, at: HostAddr, byte: u8, len: usize) {
        let d = dst(at);

        // SAFETY: as for `load`; the writes are unaligned.
        unsafe {
            match (byte, len) {
                (0, 1) => d.write(0),
                (0, 2) => d.cast::<u16>().write_unaligned(0),
                (0, 4) => d.cast::<u32>().write_unaligned(0),
                (0, 8) => d.cast::<u64>().write_unaligned(0),
                (0, 16) => d.cast::<[u64; 2]>().write_unaligned([0; 2]),
                // As in `copy`.
                (_, 0) => {}
                _ => std::ptr::write_bytes(d, byte, len),
            }
        }
    }

    /// How the `len` bytes at `a` compare with the `len` bytes at `b`, as `memcmp` orders them.
    pub fn compare(self, a: HostAddr, b: HostAddr, len: usize) -> Ordering {
        if len == 0 {
            // A slice cannot start at a null address, which an empty range may have.
            return Ordering::Equal;
        }

        // SAFETY: as for `load`, for both ranges; `len` is not 0, so neither address is null
        // (the null page is never mapped). The slices live only for the comparison.
        unsafe {
            std::slice::from_raw_parts(src(a), len).cmp(std::slice::from_raw_parts(src(b), len))
        }
    }

    /// The atomic `A` at `at`, for the duration of a borrow of `self`.
    ///
    /// Panics unless `at` is a multiple of `A`'s size: atomic accesses must be aligned.
    #[inline]
    pub fn atomic<A: Atomic>(&self, at: HostAddr) -> &A {
        assert!(
            at.0.is_multiple_of(std::mem::size_of::<A>() as u64),
            "a misaligned atomic access at {:#x}",
            at.0
        );

        // SAFETY: as for `load`, and the address is aligned (checked above). The program may
        // share the memory with other threads; it uses only atomic accesses on it while it does,
        // as its native build must.
        unsafe { A::at(at) }
    }
}

impl ProgramMemory {
    /// The registers of a frame, 64-bit words from host address `at`.
    #[inline(always)]
    pub fn registers(self, at: HostAddr) -> Registers {
        Registers {
            at,
            memory: self,
        }
    }
}

/// A frame's registers: 64-bit words in host byte order, in memory that the interpreter keeps
/// for them (its stack). Indexing is unchecked, as for any program memory: the code that names a
/// register was checked to stay inside its frame's registers when it was built.
#[derive(Clone, Copy, Debug)]
pub struct Registers {
    at: HostAddr,
    memory: ProgramMemory,
}

impl Registers {
    /// Register `i`.
    #[inline(always)]
    pub fn get(self, i: u32) -> u64 {
        self.memory.load(Ty::I64, self.at + 8 * u64::from(i))
    }

    /// Sets register `i` to `v`.
    #[inline(always)]
    pub fn set(self, i: u32, v: u64) {
        self.memory.store(Ty::I64, self.at + 8 * u64::from(i), v);
    }

    /// The host address of register 0.
    #[inline(always)]
    pub fn addr(self) -> HostAddr {
        self.at
    }

    /// Stores `values` in the first registers.
    #[inline]
    pub fn set_first(self, values: &[u64]) {
        self.memory.write_units(self.at, values);
    }

    /// Runs `f` on the first `len` registers as a slice.
    ///
    /// Panics unless the registers are 8-byte aligned.
    #[inline]
    pub fn with<R>(self, len: usize, f: impl FnOnce(&mut [u64]) -> R) -> R {
        assert!(
            self.at.0.is_multiple_of(8),
            "misaligned registers at {:#x}",
            self.at.0
        );

        if len == 0 {
            // An empty slice must not start at a null address, which `at` may be.
            return f(&mut []);
        }

        // SAFETY: `ProgramMemory::new`'s caller vouched for the registers, which are aligned
        // (checked above). Nothing else reads or writes them while `f` has the slice: the
        // interpreter reaches registers only through this frame's `Registers`.
        f(unsafe {
            std::slice::from_raw_parts_mut(
                std::ptr::with_exposed_provenance_mut(self.at.0 as usize),
                len,
            )
        })
    }
}

/// A zeroed heap allocation the program may use as its memory, freed on drop.
#[derive(Debug)]
pub struct HeapBlock {
    ptr: std::ptr::NonNull<u8>,
    layout: std::alloc::Layout,
}

impl HeapBlock {
    /// `size` zeroed bytes (at least one) aligned to `align`, a power of two; `None` when the
    /// allocator has no room or the layout is invalid.
    pub fn new(size: usize, align: usize) -> Option<HeapBlock> {
        let layout = std::alloc::Layout::from_size_align(size.max(1), align).ok()?;
        // SAFETY: `layout` has a non-zero size (`size.max(1)`).
        let ptr = std::ptr::NonNull::new(unsafe { std::alloc::alloc_zeroed(layout) })?;

        Some(HeapBlock {
            ptr,
            layout,
        })
    }

    /// The host address of the first byte, its provenance exposed for [`ProgramMemory`].
    pub fn addr(&self) -> HostAddr {
        HostAddr(self.ptr.as_ptr().expose_provenance() as u64)
    }

    /// The block's size in bytes.
    pub fn len(&self) -> usize {
        self.layout.size()
    }

    /// Whether the block is empty; it never is, since `new` allocates at least one byte.
    pub fn is_empty(&self) -> bool {
        false
    }
}

impl Drop for HeapBlock {
    fn drop(&mut self) {
        // SAFETY: `ptr` came from `alloc_zeroed` with this `layout` in `new` and is freed once.
        unsafe { std::alloc::dealloc(self.ptr.as_ptr(), self.layout) }
    }
}

// SAFETY: the block is plain bytes that the owner hands out only as addresses.
unsafe impl Send for HeapBlock {
}

// SAFETY: as above; `&HeapBlock` gives only the address and size.
unsafe impl Sync for HeapBlock {
}

mod sealed {
    pub trait Sealed {}
}

/// A plain integer that [`ProgramMemory::write_units`] stores: no padding, any bit pattern valid.
pub trait Unit: Copy + sealed::Sealed {}

/// An atomic integer type that [`ProgramMemory::atomic`] hands out.
pub trait Atomic: sealed::Sealed {
    /// The atomic at `at`.
    ///
    /// # Safety
    ///
    /// As for [`ProgramMemory::atomic`], and `at` is aligned.
    #[doc(hidden)]
    unsafe fn at<'a>(at: HostAddr) -> &'a Self;
}

macro_rules! units {
    ($($t:ty),*) => {$(
        impl sealed::Sealed for $t {}
        impl Unit for $t {}
    )*};
}

units!(u8, u16, u32, u64);

macro_rules! atomics {
    ($($atomic:ty => $scalar:ty),*) => {$(
        impl sealed::Sealed for $atomic {}
        impl Atomic for $atomic {
            #[inline(always)]
            unsafe fn at<'a>(at: HostAddr) -> &'a Self {
                // SAFETY: the caller's contract is `from_ptr`'s.
                unsafe { <$atomic>::from_ptr(std::ptr::with_exposed_provenance_mut::<$scalar>(at.0 as usize)) }
            }
        }
    )*};
}

atomics!(AtomicU8 => u8, AtomicU16 => u16, AtomicU32 => u32, AtomicU64 => u64);

#[cfg(test)]
mod tests;
