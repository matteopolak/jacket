// Fiber stacks: one anonymous mapping each, with the lowest pages made inaccessible so that a fiber
// that overflows its stack faults instead of writing into its neighbour's memory. Windows adds
// pages for the exception dispatcher (see `map_stack`).

#scope_module

Stack :: struct {
    // Lowest address of the mapping, which is the start of the guard region.
    base: *void;
    // Bytes mapped, guard included.
    size: s64;
    guard: s64;
}

#if OS == .WINDOWS {
    // The calls come from the generated bindings (`Win32`, imported in win32.jai), but for the
    // one they lack. Io's other kernel32 declarations use this library too.
    kernel32 :: #system_library "kernel32"; @native(external)
    DiscardVirtualMemory :: (VirtualAddress: *void, Size: u64) -> u32 #foreign kernel32;

    // Windows pages are 4 KiB on x64 and arm64 alike.
    page_bytes :: () -> s64 {
        return 4096;
    }

    // Windows delivers an exception on the stack of the faulting code, so a fault that finds no
    // writable memory below the stack pointer ends the process with the bare access violation. The
    // guard region is therefore three parts: inaccessible pages at the very bottom, `DISPATCH_RESERVE`
    // bytes of ordinary memory above them for the exception dispatcher, and one `PAGE_GUARD` page on
    // top. Running into that page raises `STATUS_GUARD_PAGE_VIOLATION` with the reserve still below,
    // which is where overflow.jai reports it.
    DISPATCH_RESERVE :: 128 * 1024;

    // Bytes of the guard region that no access may touch.
    GUARD_NO_ACCESS :: 16384;

    map_stack :: (size: s64, guard: s64) -> *void {
        base := Windows_Api.VirtualAlloc(null, cast(u64) size, Windows_Api.MEM_RESERVE | Windows_Api.MEM_COMMIT, Windows_Api.PAGE_READWRITE);
        if !base return null;

        previous: u32;
        page := page_bytes();
        ok := Windows_Api.VirtualProtect(base, cast(u64) GUARD_NO_ACCESS, Windows_Api.PAGE_NOACCESS, *previous) != 0;
        ok = ok && Windows_Api.VirtualProtect(base + guard - page, cast(u64) page, Windows_Api.PAGE_READWRITE | Windows_Api.PAGE_GUARD, *previous) != 0;

        if !ok {
            Windows_Api.VirtualFree(base, 0, Windows_Api.MEM_RELEASE);
            return null;
        }

        return base;
    }

    unmap_stack :: (base: *void, size: s64) {
        Windows_Api.VirtualFree(base, 0, Windows_Api.MEM_RELEASE);
    }

    discard_pages :: (address: *void, size: s64) {
        DiscardVirtualMemory(address, cast(u64) size);
    }
} else {
    libc :: #system_library "libc"; @native(external)
    getpagesize :: () -> s32 #foreign libc;

    // `size_t` and `off_t` follow the pointer size: C's `mmap` takes a 32-bit offset on a 32-bit CPU.
    #if size_of(*void) == 8 {
        Length :: u64;
        Offset :: s64;
    } else {
        Length :: u32;
        Offset :: s32;
    }

    mmap :: (address: *void, length: Length, protection: s32, flags: s32, descriptor: s32, offset: Offset) -> *void #foreign libc;
    mprotect :: (address: *void, length: Length, protection: s32) -> s32 #foreign libc;
    munmap :: (address: *void, length: Length) -> s32 #foreign libc; @MaybeFreesArgument
    madvise :: (address: *void, length: Length, advice: s32) -> s32 #foreign libc;

    page_bytes :: () -> s64 {
        return cast(s64) getpagesize();
    }

    map_stack :: (size: s64, guard: s64) -> *void {
        // MAP_PRIVATE | MAP_ANONYMOUS, not reserving swap (MAP_NORESERVE); Linux also gets MAP_STACK.
        #if OS == .MACOS flags: s32 = 0x1002 | 0x40;
        else flags: s32 = 0x22 | 0x4000 | 0x20000;
        base := mmap(null, cast(Length) size, 3, flags, -1, 0);
        if base == cast(*void) -1 return null;

        if mprotect(base, cast(Length) guard, 0) != 0 {
            munmap(base, cast(Length) size);
            return null;
        }

        return base;
    }

    unmap_stack :: (base: *void, size: s64) {
        munmap(base, cast(Length) size);
    }

    // The pages stay mapped and read back as zeros; the system takes their memory back at once.
    discard_pages :: (address: *void, size: s64) {
        // macOS keeps the pages of a madvise range resident until it is short of memory, so a fresh
        // zero-fill mapping goes over the old one instead.
        #if OS == .MACOS mmap(address, cast(Length) size, 3, 0x1002 | 0x40 | 0x10, -1, 0);
        else madvise(address, cast(Length) size, 4); // MADV_DONTNEED
    }
}

// A stack of at least `bytes` bytes (rounded up to whole pages), or a zero `base`.
stack_allocate :: (bytes: s64) -> Stack {
    page := page_bytes();
    guard := max(page, 16384);
    guard = (guard + page - 1) / page * page;

    size := (max(bytes, guard + page * 4) + page - 1) / page * page;

    // The room the exception dispatcher needs is added on top, so the usable stack stays `bytes`.
    #if OS == .WINDOWS {
        guard += DISPATCH_RESERVE + page;
        size += DISPATCH_RESERVE + page;
    }

    base := map_stack(size, guard);

    stack: Stack;

    if base stack = .{ base, size, guard };

    return stack;
}

stack_release :: (stack: Stack) {
    if stack.base unmap_stack(stack.base, stack.size);
}

// How far below the caller's frame a discard starts. The calls that discard run in that space, so it
// must stay untouched. 2 KiB is enough on macOS and Linux; `DiscardVirtualMemory` goes deeper than
// that into the stack (a margin of 2 KiB crashed on Windows, 6 KiB did not).
#if OS == .WINDOWS {
    DISCARD_MARGIN :: 16384;
} else {
    DISCARD_MARGIN :: 2048;
}

// Gives the memory of the stack's whole pages that lie `DISCARD_MARGIN` bytes or more below `frame`
// back to the system. The pages stay mapped (and the guard untouched); their next use finds zeros on
// macOS and Linux and unspecified contents on Windows. `frame` is an address in the frame of the
// running procedure: everything below it must be dead, and the margin is left for the calls that
// do this.
stack_discard_below :: (stack: Stack, frame: *void) {
    page := page_bytes();
    low := cast(s64) stack.base + stack.guard;
    high := (cast(s64) frame - DISCARD_MARGIN) / page * page;

    if high <= low || high > cast(s64) stack.base + stack.size return;

    discard_pages(cast(*void) low, high - low);
}
