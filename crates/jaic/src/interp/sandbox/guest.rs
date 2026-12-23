//! The sandboxed program's memory, reached through the addresses it passes to the libc
//! stand-ins, read and written at the program's own layout: where its addresses are in host
//! memory comes from the interpreter's `AddressMap`, the byte order and the widths of a pointer
//! and a `size_t` from its `DataLayout`, for the length of each call (`with_memory`).
//!
//! The interpreter hands programs real host addresses and checks none of them: an interpreted
//! load or store dereferences its address as is. A stand-in that reads or writes through an
//! argument is therefore exactly as trusted as the program's own accesses, and a wrong address
//! is the program's bug, as it would be in native code. These functions go through the
//! interpreter's `ProgramMemory`, so the stand-ins never dereference raw addresses themselves.

use std::cell::Cell;

use crate::interp::addresses::AddressMap;
use crate::layout::DataLayout;
use crate::program_memory::{ProgramMemory, Unit};

/// The program memory a stand-in sees.
#[derive(Clone, Copy)]
struct Memory {
    /// Loads and stores at host addresses.
    access: ProgramMemory,
    /// Where the program's addresses are in host memory.
    addresses: AddressMap,
    layout: DataLayout,
}

thread_local! {
    /// Set only while a stand-in runs (`with_memory`): there is no program memory otherwise,
    /// and no layout to guess.
    static MEMORY: Cell<Option<Memory>> = const { Cell::new(None) };
}

/// The program memory of the stand-in running on this thread.
#[inline]
fn memory() -> Memory {
    MEMORY
        .get()
        .expect("a libc stand-in reached program memory outside `with_memory`")
}

/// Run `f`, a stand-in, on program memory laid out as `layout` and mapped by `addresses`.
pub(in crate::interp) fn with_memory<R>(
    access: ProgramMemory,
    addresses: AddressMap,
    layout: DataLayout,
    f: impl FnOnce() -> R,
) -> R {
    let outer = MEMORY.replace(Some(Memory {
        access,
        addresses,
        layout,
    }));
    let result = f();

    MEMORY.set(outer);
    result
}

/// Make host memory the program memory of this thread's stand-ins from now on, for tests that
/// call them directly.
#[cfg(test)]
pub(in crate::interp) fn use_host_memory() {
    use_host_memory_laid_out(DataLayout::host());
}

/// The same for a program whose records are laid out by `layout`, whatever the host's is.
#[cfg(test)]
pub(in crate::interp) fn use_host_memory_laid_out(layout: DataLayout) {
    MEMORY.set(Some(Memory {
        access: ProgramMemory::for_tests(),
        addresses: AddressMap::HOST,
        layout,
    }));
}

/// The layout of the program memory stand-ins are reaching.
pub(in crate::interp) fn layout() -> DataLayout {
    memory().layout
}

/// The accessor and the host address of program address `addr`.
#[inline]
fn host(addr: u64) -> (ProgramMemory, u64) {
    let memory = memory();

    (memory.access, memory.addresses.host(addr))
}

/// The unsigned integer of `width` bytes at `addr`, in the program's byte order.
pub(in crate::interp) fn read_uint(addr: u64, width: u8) -> u64 {
    let (access, at) = host(addr);

    access.read_uint(at, usize::from(width), layout().endian)
}

/// Stores the low `width` bytes of `value` at `addr`, in the program's byte order.
pub(in crate::interp) fn write_uint(addr: u64, width: u8, value: u64) {
    let (access, at) = host(addr);

    access.write_uint(at, usize::from(width), layout().endian, value);
}

/// The pointer at `addr`, as wide as the program's.
pub(in crate::interp) fn read_word(addr: u64) -> u64 {
    read_uint(addr, layout().pointer_size)
}

/// Stores the pointer `value` at `addr`, as wide as the program's.
pub(in crate::interp) fn write_word(addr: u64, value: u64) {
    write_uint(addr, layout().pointer_size, value);
}

/// The `size_t` at `addr`.
pub(in crate::interp) fn read_size(addr: u64) -> u64 {
    read_uint(addr, layout().c.size_t)
}

/// Stores the `size_t` `value` at `addr`.
pub(in crate::interp) fn write_size(addr: u64, value: u64) {
    write_uint(addr, layout().c.size_t, value);
}

/// The byte at `addr`.
pub(in crate::interp) fn read_u8(addr: u64) -> u8 {
    read_uint(addr, 1) as u8
}

/// The `u32` at `addr`, in the program's byte order.
#[cfg(test)]
pub(super) fn read_u32(addr: u64) -> u32 {
    read_uint(addr, 4) as u32
}

/// The `u64` at `addr`, in the program's byte order.
pub(in crate::interp) fn read_u64(addr: u64) -> u64 {
    read_uint(addr, 8)
}

/// The `i64` at `addr`, in the program's byte order.
pub(super) fn read_i64(addr: u64) -> i64 {
    read_uint(addr, 8) as i64
}

/// A copy of the `len` bytes at `addr`.
pub(in crate::interp) fn read_bytes(addr: u64, len: usize) -> Vec<u8> {
    let (access, at) = host(addr);

    access.read_vec(at, len)
}

/// Stores the byte `value` at `addr`.
pub(super) fn write_u8(addr: u64, value: u8) {
    write_uint(addr, 1, u64::from(value));
}

/// Stores the `u16` `value` at `addr`, in the program's byte order.
pub(in crate::interp) fn write_u16(addr: u64, value: u16) {
    write_uint(addr, 2, value as u64);
}

/// Stores the `u32` `value` at `addr`, in the program's byte order.
pub(in crate::interp) fn write_u32(addr: u64, value: u32) {
    write_uint(addr, 4, value as u64);
}

/// Stores the `i32` `value` at `addr`, in the program's byte order.
pub(super) fn write_i32(addr: u64, value: i32) {
    write_uint(addr, 4, value as u32 as u64);
}

/// Stores the `u64` `value` at `addr`, in the program's byte order.
pub(in crate::interp) fn write_u64(addr: u64, value: u64) {
    write_uint(addr, 8, value);
}

/// Stores `bytes` at `addr`.
pub(in crate::interp) fn write_bytes(addr: u64, bytes: &[u8]) {
    let (access, at) = host(addr);

    access.write(at, bytes);
}

/// Stores `units` at `addr`, which need not be aligned for `T`: a name inside a structure the
/// program laid out is as aligned as the program made it.
pub(in crate::interp) fn write_units<T: Unit>(addr: u64, units: &[T]) {
    let (access, at) = host(addr);

    access.write_units(at, units);
}

/// Copies `len` bytes from `src` to `dst`; the ranges may overlap.
pub(super) fn copy(dst: u64, src: u64, len: usize) {
    let (access, to) = host(dst);

    access.copy(to, host(src).1, len);
}

/// Sets the `len` bytes at `dst` to `byte`.
pub(in crate::interp) fn fill(dst: u64, byte: u8, len: usize) {
    let (access, at) = host(dst);

    access.fill(at, byte, len);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_stored_at_an_odd_address() {
        use_host_memory();
        let mut buffer = [0u8; 8];
        let at = buffer.as_mut_ptr().expose_provenance() as u64 + 1;

        write_units(at, &[0x0201u16, 0x0403]);
        assert_eq!(buffer[1..5], [1, 2, 3, 4]);
    }
}
