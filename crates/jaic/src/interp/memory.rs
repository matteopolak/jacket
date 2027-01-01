//! Reading and writing program memory, for the compiler and for interpreted loads and stores.
use super::arith::plain_address;
use super::proc_addr::proc_of;
use super::trap::{Trap, null_access};
use super::{Interp, Res};
use crate::ir::Ty;
use crate::program_memory::HostAddr;

/// What a load or store of the running frame is compared with, worked out once for the frame:
/// neither the addresses nor the end of the live stack change while its own ops run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrameChecks {
    /// How many addresses from 4096 on are plain ones (`plain_address`).
    plain: u64,
    /// The host address where the live stack ends, and how many bytes follow (`dead_stack`).
    dead: HostAddr,
    dead_len: u64,
}

/// The stand-ins that read or write the program's memory through its pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemoryCheck {
    Copy,
    Set,
    Compare,
    Length,
    Strings,
    BoundedStrings,
}

impl MemoryCheck {
    pub(super) fn of(symbol: &str) -> Option<MemoryCheck> {
        Some(match symbol {
            "memcpy" | "memmove" => MemoryCheck::Copy,
            "memset" => MemoryCheck::Set,
            "memcmp" => MemoryCheck::Compare,
            "strlen" => MemoryCheck::Length,
            "strcmp" => MemoryCheck::Strings,
            "strncmp" => MemoryCheck::BoundedStrings,
            _ => return None,
        })
    }
}

impl Interp {
    /// The checks of the innermost frame.
    #[inline]
    pub(super) fn frame_checks(&self) -> FrameChecks {
        FrameChecks {
            plain: self.addresses.data_limit() - 4096,
            dead: self.stack.addr() + self.sp,
            dead_len: (self.stack.room() as u64 * 8).wrapping_sub(self.sp),
        }
    }

    /// Asserts, in a debug build, that `checks` still are the innermost frame's.
    #[inline(always)]
    pub(super) fn assert_frame_checks(&self, checks: &FrameChecks) {
        debug_assert_eq!(*checks, self.frame_checks(), "a call left another stack");
    }

    /// Whether `load` finds nothing wrong with `addr`, which `checks` is for. An address that
    /// fails goes to `load`, which looks at it closely.
    #[inline(always)]
    pub(super) fn plainly_readable(&self, checks: &FrameChecks, addr: u64) -> bool {
        let host = self.host_addr(addr);

        addr.wrapping_sub(4096) < checks.plain
            && host.0.wrapping_sub(checks.dead.0) >= checks.dead_len
            && self.heap.poison(host) == 0
    }

    /// `plainly_readable` for `store`.
    #[inline(always)]
    pub(super) fn plainly_writable(&self, checks: &FrameChecks, addr: u64) -> bool {
        self.plainly_readable(checks, addr) && !self.read_only.contains(self.host_addr(addr))
    }

    /// `load` for an address that is not `plainly_readable`.
    #[cold]
    #[inline(never)]
    pub(super) fn load_checked(&self, ty: Ty, addr: u64) -> Res<u64> {
        self.load(ty, addr)
    }

    /// `store` for an address that is not `plainly_writable`.
    #[cold]
    #[inline(never)]
    pub(super) fn store_checked(&self, ty: Ty, addr: u64, v: u64) -> Res<()> {
        self.store(ty, addr, v)
    }

    /// The host address of program address `addr` (`AddressMap::host`).
    #[inline(always)]
    pub(crate) fn host_addr(&self, addr: u64) -> super::addresses::HostAddr {
        self.addresses.host(addr)
    }

    /// How the program's addresses map to host memory.
    #[inline(always)]
    pub(crate) fn addresses(&self) -> super::AddressMap {
        self.addresses
    }

    /// The unsigned integer of `size` bytes at `addr`, in the program's byte order. Like a
    /// load, it goes through the program's address unchecked.
    #[inline]
    pub(super) fn peek(&self, addr: u64, size: usize) -> u64 {
        self.memory
            .read_uint(self.host_addr(addr), size, self.layout.endian)
    }

    /// Store the `size`-byte unsigned integer `value` at `addr`, in the program's byte order.
    /// Like a store, it goes through the program's address unchecked.
    #[inline]
    pub(super) fn poke(&self, addr: u64, size: usize, value: u64) {
        self.memory
            .write_uint(self.host_addr(addr), size, self.layout.endian, value);
    }

    /// Loads and stores of program memory at host addresses.
    #[inline(always)]
    pub(super) fn memory(&self) -> crate::program_memory::ProgramMemory {
        self.memory
    }

    /// The program address of host address `host`, the inverse of `host_addr`.
    #[inline(always)]
    pub(crate) fn program_addr(&self, host: super::addresses::HostAddr) -> u64 {
        self.addresses.program(host)
    }

    // The compiler's own accesses to program memory (reading `#run` results, the arguments of
    // `compiler_*` calls, writing their out-parameters) go through `probe`, so an address the
    // program made up is an error instead of a crash. Interpreted loads and stores do not: they
    // behave like the native program's.

    /// `len` bytes of program memory at `addr`, or `None` when they cannot all be read.
    pub fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        self.probe.read_vec(self.host_addr(addr), len)
    }

    /// Fill `out` from program memory at `addr`; false when it cannot all be read.
    pub fn read_into(&self, addr: u64, out: &mut [u8]) -> bool {
        self.probe.read(self.host_addr(addr), out)
    }

    /// The `s64`/`u64` at `addr` in program memory, or `None` when it cannot be read.
    pub fn read_u64(&self, addr: u64) -> Option<u64> {
        let mut out = [0; 8];

        self.probe
            .read(self.host_addr(addr), &mut out)
            .then(|| self.layout.read_u64(&out))
    }

    /// The pointer at `addr` in program memory, or `None` when it cannot be read.
    pub fn read_ptr(&self, addr: u64) -> Option<u64> {
        let mut out = [0; 8];
        let out = &mut out[..self.layout.pointer_size as usize];

        self.probe
            .read(self.host_addr(addr), out)
            .then(|| self.layout.read_ptr(out))
    }

    /// The count and data pointer of the `string` or view at `addr`, or `None` when they
    /// cannot be read.
    pub fn read_view(&self, addr: u64) -> Option<(u64, u64)> {
        let view = self.layout.builtins().view;

        Some((
            self.read_u64(addr + view.count)?,
            self.read_ptr(addr + view.data)?,
        ))
    }

    /// Store `bytes` at `addr` in program memory; false when it cannot be written.
    #[must_use]
    pub fn write(&mut self, addr: u64, bytes: &[u8]) -> bool {
        self.probe.write(self.host_addr(addr), bytes)
    }

    /// `read` for a pointer an intrinsic or emulated library call was given: a trap when the
    /// memory cannot be read.
    pub(super) fn fetch(&self, addr: u64, len: usize) -> Res<Vec<u8>> {
        match self.read(addr, len) {
            Some(bytes) => Ok(bytes),
            None => self.unreadable(addr, len),
        }
    }

    /// Fill `out` from the operand of an interpreted instruction. A bad pointer is reported as
    /// `fetch` reports it, but only the first access to a page costs a system call: these run
    /// once per step of a program's inner loop.
    pub(super) fn load_operand(&self, addr: u64, out: &mut [u8]) -> Res<()> {
        let host = self.host_addr(addr);

        if self.probe.remembered(host, out.len(), false) {
            self.memory().read(host, out);
        } else if self.probe.read(host, out) {
            self.probe.remember(host, out.len(), false);
        } else {
            return self.unreadable(addr, out.len());
        }

        Ok(())
    }

    /// `load_operand` for the operand an instruction writes.
    pub(super) fn store_operand(&mut self, addr: u64, bytes: &[u8]) -> Res<()> {
        self.check_writable(addr, bytes.len())?;
        let host = self.host_addr(addr);

        if self.probe.remembered(host, bytes.len(), true) {
            self.memory().write(host, bytes);
        } else if self.probe.write(host, bytes) {
            self.probe.remember(host, bytes.len(), true);
        } else if addr < 4096 {
            return self.null_trap(null_access("write", addr));
        } else {
            return Err(Trap::unwritable(addr, bytes.len()).at(self.loc));
        }

        Ok(())
    }

    /// How long the `timespec` at `addr` says to sleep; `None` when it holds no such time, which
    /// `nanosleep` refuses.
    pub(super) fn fetch_sleep(&self, addr: u64) -> Res<Option<std::time::Duration>> {
        let (secs, nanos) = self.fetch_timespec(addr)?;
        let is_time = (secs as i64) >= 0 && nanos < 1_000_000_000;

        Ok(is_time.then(|| std::time::Duration::new(secs, nanos as u32)))
    }

    /// The `struct timespec` at `addr` an emulated library call was given, as seconds and
    /// nanoseconds: a 64-bit `time_t` (every target the interpreter runs has one, 32-bit Linux
    /// through its `*64` time entry points) then a `long` of `CModel::time_long` bytes.
    pub(super) fn fetch_timespec(&self, addr: u64) -> Res<(u64, u64)> {
        let secs = self.fetch_u64(addr)?;
        let long = usize::from(self.layout.c.time_long);
        let nanos = self.layout.read_uint(&self.fetch(addr + 8, long)?);

        Ok((secs, nanos))
    }

    /// `read_u64` for a pointer an intrinsic or emulated library call was given.
    pub(super) fn fetch_u64(&self, addr: u64) -> Res<u64> {
        match self.read_u64(addr) {
            Some(v) => Ok(v),
            None => self.unreadable(addr, 8),
        }
    }

    /// `read_view` for a `string` or view an intrinsic or emulated library call was given.
    pub(super) fn fetch_view(&self, addr: u64) -> Res<(usize, u64)> {
        let size = self.layout.builtins().view.size as usize;

        match self.read_view(addr) {
            Some((count, data)) => Ok((count as usize, data)),
            None => self.unreadable(addr, size),
        }
    }

    /// Store the pointer-sized `value` at `addr`: a trap when the memory cannot be written.
    pub(super) fn put_ptr(&mut self, addr: u64, value: u64) -> Res<()> {
        let size = self.layout.pointer_size as usize;
        let mut bytes = [0; 8];

        self.layout.write_ptr(&mut bytes, value);
        self.put(addr, &bytes[..size])
    }

    /// `write` for a pointer an intrinsic or emulated library call was given: a trap when the
    /// memory cannot be written.
    pub(super) fn put(&mut self, addr: u64, bytes: &[u8]) -> Res<()> {
        self.check_writable(addr, bytes.len())?;

        if self.write(addr, bytes) {
            return Ok(());
        }

        if addr < 4096 {
            return self.null_trap(null_access("write", addr));
        }

        Err(Trap::unwritable(addr, bytes.len()).at(self.loc))
    }

    fn unreadable<T>(&self, addr: u64, len: usize) -> Res<T> {
        if addr < 4096 {
            return self.null_trap(null_access("read", addr));
        }

        Err(Trap::unreadable(addr, len).at(self.loc))
    }

    /// Load a `ty` from program memory, as interpreted code does: only an address in the
    /// never-mapped first page, or a procedure's tagged address, is refused.
    #[inline(always)]
    pub(super) fn load(&self, ty: Ty, addr: u64) -> Res<u64> {
        let ty = self.addresses.int_ty(ty);

        if !plain_address(addr, self.addresses.data_limit()) {
            return self.load_unusual(ty, addr);
        }

        let host = self.host_addr(addr);

        if self.dead_stack(host) {
            return self.dead_stack_trap("read", addr);
        }

        let poison = self.heap.poison(host);

        if poison != 0 {
            return self.heap_trap("read", addr, poison);
        }

        Ok(self.in_register_order(ty, self.memory.load(ty, host)))
    }

    /// Whether host address `host` lies in the running thread's interpreter stack above its
    /// innermost frame: memory of procedures that have returned, which the next call reuses.
    /// A pointer there outlived its procedure. A subtraction and a comparison, cheap enough for
    /// every load and store.
    ///
    /// ```text
    /// stack start         start + sp                 start + room
    /// | live frames       | returned frames (dead)   |
    /// ```
    #[inline(always)]
    pub(super) fn dead_stack(&self, host: HostAddr) -> bool {
        let host = host.0;
        let live_end = self.stack.addr().0.wrapping_add(self.sp);

        host.wrapping_sub(live_end) < (self.stack.room() as u64 * 8).wrapping_sub(self.sp)
    }

    /// The trap for an `access` ("read", "write", ...) at `addr`, where [`Self::dead_stack`] is.
    #[cold]
    pub(super) fn dead_stack_trap<T>(&self, access: &str, addr: u64) -> Res<T> {
        self.trap_of(
            super::trap::TrapKind::DeadStack,
            format!("use of stack memory after its procedure returned: {access} at {addr:#x}"),
        )
    }

    /// The trap for an `access` ("read", "write") at `addr` that touched `poison` heap memory
    /// (`heap_arena`): a block the program freed, or the guard after a live block.
    #[cold]
    pub(super) fn heap_trap<T>(&self, access: &str, addr: u64, poison: u8) -> Res<T> {
        if poison & super::heap_arena::FREED != 0 {
            return self.trap_of(
                super::trap::TrapKind::UseAfterFree,
                format!(
                    "use after free: {access} at {addr:#x}, in memory the program already freed"
                ),
            );
        }

        self.trap_of(
            super::trap::TrapKind::HeapOverflow,
            format!("heap buffer overflow: {access} at {addr:#x}, past the end of a block"),
        )
    }

    /// `v`, loaded from or about to be stored to program memory as a `ty`, with its bytes in
    /// the other order when the program's differs from the host's.
    #[inline(always)]
    pub(super) fn in_register_order(&self, ty: Ty, v: u64) -> u64 {
        if self.swap_bytes {
            swap_scalar(ty, v)
        } else {
            v
        }
    }

    #[cold]
    fn load_unusual(&self, ty: Ty, addr: u64) -> Res<u64> {
        if addr < 4096 {
            return self.null_trap(null_access("read", addr));
        }

        if proc_of(self.proc_width(), addr).is_some() {
            return self.trap("read through a procedure address");
        }

        if addr >= self.addresses.data_limit() {
            return self.trap(format!(
                "invalid memory access: read through an address no memory has ({addr:#x})"
            ));
        }

        Ok(self.in_register_order(ty, self.memory.load(ty, self.host_addr(addr))))
    }

    #[inline(always)]
    pub(super) fn store(&self, ty: Ty, addr: u64, v: u64) -> Res<()> {
        let ty = self.addresses.int_ty(ty);
        let host = self.host_addr(addr);

        if addr.wrapping_sub(4096) >= self.addresses.data_limit() - 4096
            || self.read_only.contains(host)
        {
            return self.refused_store(addr);
        }

        if self.dead_stack(host) {
            return self.dead_stack_trap("write", addr);
        }

        let poison = self.heap.poison(host);

        if poison != 0 {
            return self.heap_trap("write", addr, poison);
        }

        self.memory.store(ty, host, self.in_register_order(ty, v));
        Ok(())
    }

    /// A trap when interpreted code would write `len` bytes at `addr` in read-only data or in
    /// the stack of a procedure that has returned.
    #[inline(always)]
    pub(super) fn check_writable(&self, addr: u64, len: usize) -> Res<()> {
        let host = self.host_addr(addr);

        if self.read_only.overlaps(host, len) {
            return self.refused_store(addr);
        }

        if self.dead_stack(host) {
            return self.dead_stack_trap("write", addr);
        }

        let poison = self.heap.poison_in(host, len);

        if poison != 0 {
            return self.heap_trap("write", addr, poison);
        }

        Ok(())
    }

    /// A trap when a host `memcpy`, `memmove`, `memset`, `memcmp`, `strlen`, `strcmp` or
    /// `strncmp` stand-in would touch memory an interpreted load or store may not: the null page,
    /// an address no memory has, read-only data (for a write), the stack of a procedure that has
    /// returned, or a freed block or the guard after one (`heap_arena`). The stand-ins read and
    /// write host memory directly, so the check runs before them, over exactly the bytes each one
    /// would touch, and the trap names the call.
    pub(super) fn check_libc_access(
        &self,
        check: MemoryCheck,
        symbol: &str,
        args: &[u64],
    ) -> Res<()> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let range =
            |access: &str, at: u64, len: u64| self.check_libc_range(symbol, access, at, len);

        match check {
            MemoryCheck::Copy => {
                range("write", arg(0), arg(2))?;
                range("read", arg(1), arg(2))
            }
            MemoryCheck::Set => range("write", arg(0), arg(2)),
            MemoryCheck::Compare => {
                range("read", arg(0), arg(2))?;
                range("read", arg(1), arg(2))
            }
            MemoryCheck::Length => {
                let mut n = 0;

                loop {
                    range("read", arg(0).wrapping_add(n), 1)?;

                    if self.peek(arg(0).wrapping_add(n), 1) == 0 {
                        return Ok(());
                    }

                    n += 1;
                }
            }
            MemoryCheck::Strings | MemoryCheck::BoundedStrings => {
                let limit = if check == MemoryCheck::BoundedStrings {
                    arg(2)
                } else {
                    u64::MAX
                };
                let mut n = 0;

                // Walk the strings as the stand-in does, up to the byte it stops at.
                while n < limit {
                    let (a, b) = (arg(0).wrapping_add(n), arg(1).wrapping_add(n));

                    range("read", a, 1)?;
                    range("read", b, 1)?;

                    let x = self.peek(a, 1);

                    if x != self.peek(b, 1) || x == 0 {
                        break;
                    }

                    n += 1;
                }

                Ok(())
            }
        }
    }

    /// `check_libc_access` for the `len` bytes at `at` that `symbol` reads or writes (`access`).
    fn check_libc_range(&self, symbol: &str, access: &str, at: u64, len: u64) -> Res<()> {
        if len == 0 {
            return Ok(());
        }

        self.check_range(access, at, len).map_err(|trap| {
            trap.map_message(|message| format!("{message} (in the call to `{symbol}`)"))
        })
    }

    fn check_range(&self, access: &str, at: u64, len: u64) -> Res<()> {
        if at < 4096 {
            return self.null_trap(null_access(access, at));
        }

        let host = self.host_addr(at);
        let past = at.checked_add(len);

        let (Ok(size), Some(past)) = (usize::try_from(len), past) else {
            return self.trap(format!(
                "invalid memory access: {access} through an address no memory has ({at:#x})"
            ));
        };

        if past > self.addresses.data_limit() {
            return self.trap(format!(
                "invalid memory access: {access} through an address no memory has ({at:#x})"
            ));
        }

        if access == "write" && self.read_only.overlaps(host, size) {
            return self.refused_store(at);
        }

        if self.dead_stack(host) || self.dead_stack(host + (len - 1)) {
            return self.dead_stack_trap(access, at);
        }

        let poison = self.heap.poison_in(host, size);

        if poison != 0 {
            return self.heap_trap(access, at, poison);
        }

        if !self.probe.accessible(host, size, access == "write") {
            return self.trap(format!(
                "invalid memory access: {access} through an address no memory has ({at:#x})"
            ));
        }

        Ok(())
    }

    /// A trap when a copy or a comparison would read a byte of the `len` at `addr` that a load may
    /// not: what `check_writable` is to a write. An address no memory has faults, as in a load.
    #[inline]
    pub(super) fn check_readable(&self, addr: u64, len: u64) -> Res<()> {
        if len == 0 {
            return Ok(());
        }

        let host = self.host_addr(addr);

        if self.dead_stack(host) || self.dead_stack(host + (len - 1)) {
            return self.dead_stack_trap("read", addr);
        }

        let poison = self.heap.poison_in(host, len as usize);

        if poison != 0 {
            return self.heap_trap("read", addr, poison);
        }

        Ok(())
    }

    #[cold]
    pub(super) fn refused_store<T>(&self, addr: u64) -> Res<T> {
        if addr < 4096 {
            return self.null_trap(null_access("write", addr));
        }

        if addr >= self.addresses.data_limit() {
            return self.trap(format!(
                "invalid memory access: write through an address no memory has ({addr:#x})"
            ));
        }

        self.trap(format!(
            "cannot write to a string literal or other constant (read-only memory at {addr:#x}); copy it first, for example with `copy_string`"
        ))
    }
}

/// The bytes of the `ty` held in the low bytes of `v`, reversed.
pub(super) fn swap_scalar(ty: Ty, v: u64) -> u64 {
    match ty {
        Ty::I16 => u64::from((v as u16).swap_bytes()),
        Ty::I32 | Ty::F32 => u64::from((v as u32).swap_bytes()),
        Ty::I64 | Ty::F64 | Ty::Ptr => v.swap_bytes(),
        _ => v,
    }
}
