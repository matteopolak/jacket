// The C library calls the runtime, the allocators and the file backends make directly, declared once.
// They have no dependency on Basic, so the runtime can use them before any context exists.
//
// The wrappers take `u64` sizes and pass C's `size_t`, which is 4 bytes on a 32-bit target: a
// 64-bit argument after a pointer would land in the wrong register on ARM.
// C's `size_t` and `ssize_t`, as wide as a pointer: what `#foreign` declarations of C calls
// take and return for sizes.
//
// The platform-specific parts of `Socket`, `rpmalloc` and the shared C-library declarations are organised as follows under `stdlib/`.
//
// ## Where the platform code lives
//
// - **Socket.** `Socket/module.jai` loads `internal/net/socket.jai`. That file `#load`s a generated ABI file per OS (`socket-abi-{macos,linux,android,windows}.jai`), the shared `socket-posix.jai` and `socket-cmsg.jai`.
// - **rpmalloc.** `internal/bindings/rpmalloc-{heaps,sdk,callbacks}` have one `#if` block per (OS, CPU, profile). Library and symbol names must be string literals, so they cannot be computed. Unsupported combinations hit `#assert false`.
// - **libc.** `internal/libc` declares `c_malloc`, `c_realloc`, `c_free`, `c_abort`, `c_exit`, `c_strerror` and `c_getenv` once. Declare a further C call there, not in the file that needs it.
// - **Other shared files.** `internal/files/windows-text.jai` holds UTF-8 and UTF-16 conversions. `internal/numerics/ui_types.jai` serves `GetRect` and `GetRect_LeftHanded`.
// - **Import names.** Import internal code under a descriptive module name, such as `Windows_Api`, `Posix_Api` or `Event_Records`, never a letter or `Native`.
//
// ## Changing it
//
// - **Socket ABI.** Edit `socket-abi-<os>.jai` in `stdlib/internal/net/` directly. The Linux file has the 64-bit layout, with `size_t`-, `ssize_t`- and `long`-wide fields declared as the POSIX binding's per-CPU `size_t` and `ssize_t`, so the same file serves 32-bit CPUs. A type whose members the POSIX binding declares the same is `P.name`, so a program that imports both modules sees one `sockaddr_in`; only the types with Socket's typed fields (`addrinfo`, the flag and protocol enums) are declared here. `Socket/tests/linux-layout.jai` checks the sizes.
// - **rpmalloc profiles.** `SUPPORTED` in `tools/binding_providers/rpmalloc_profiles.py` lists the profiles the native builds produce; add a profile there and a matching `#if` block to each `internal/bindings/rpmalloc-*` file. Options are module parameters (`ENABLE_ASSERTS`, `ENABLE_STATISTICS`, ...).
// - **C library bindings** (`stdlib/*/declarations.jai`). See C library bindings.
// - **How public modules expose internal code.** There are two ways:
//   - **`#load` into their own scope.** This is the usual way.
//   - **Re-export a private module with `using Declarations :: #import "internal/bindings/..."`.** `POSIX` (which re-exports each part of `internal/bindings/posix`), `Windows`, `Curl` and `Objective_C` do this, and `tools/binding_providers/config.py` lists them as `REEXPORTED`. The library's own code imports the private modules directly, so a project that ships its own `POSIX` never reaches the library's internals through it.
#if size_of(*void) == 4 {
    C_Size :: u32;
    C_Signed_Size :: s32;
} else {
    C_Size :: u64;
    C_Signed_Size :: s64;
}

#scope_file
libc :: #system_library "libc"; @native(external)

malloc :: (size: C_Size) -> *void #foreign libc;
realloc :: (memory: *void, size: C_Size) -> *void #foreign libc;
memmove :: (destination: *void, source: *void, count: C_Size) -> *void #foreign libc;

#if OS != .WINDOWS {
    read :: (fd: s32, data: *void, count: C_Size) -> C_Signed_Size #foreign libc;
    write :: (fd: s32, data: *void, count: C_Size) -> C_Signed_Size #foreign libc; @WritesOutput(0)
}

#if OS == .ANDROID {
    liblog :: #system_library "liblog"; @native(external)
    android_log_write :: (priority: s32, tag: *u8, text: *u8) -> s32 #foreign liblog "__android_log_write";
}

#scope_export
c_malloc :: inline (size: u64) -> *void #no_context {
    return malloc(cast,trunc(C_Size) size);
}

c_realloc :: inline (memory: *void, size: u64) -> *void #no_context {
    return realloc(memory, cast,trunc(C_Size) size);
}

c_free :: (memory: *void) #foreign libc "free"; @FreesArgument

c_memmove :: inline (destination: *void, source: *void, count: u64) -> *void #no_context {
    return memmove(destination, source, cast,trunc(C_Size) count);
}

// The malloc zone that owns the block starting at `memory`, or null when no zone does; safe for any address.
// Interior pointers may be reported as foreign. With [c_malloc_size] this is how a pointer is checked against the
// C allocator without reading it.
#if OS == .MACOS || OS == .IOS {
    c_malloc_zone_from_ptr :: (memory: *void) -> *void #foreign libc "malloc_zone_from_ptr";

    // The size of the malloc block starting at `memory`, or 0 when `memory` does not start a live block.
    c_malloc_size :: (memory: *void) -> C_Size #foreign libc "malloc_size";
}

// The system's own report of what the processor can do: `sysctlbyname` reads a zero-terminated name such as
// "hw.optional.arm.FEAT_SHA256" into `old`, and `getauxval` reads an entry of the auxiliary vector (16 is `AT_HWCAP`).
// They are declared here, not taken from the generated POSIX parts: those parts hold the whole of the system's
// declarations, and `Extensions/SIMD` is loaded by every program that searches text.
#if OS == .MACOS || OS == .IOS {
    c_sysctlbyname :: (name: *u8, old: *void, old_size: *u64, new: *void, new_size: u64) -> s32 #foreign libc "sysctlbyname";
}

#if OS == .LINUX || OS == .ANDROID {
    c_getauxval :: (kind: u64) -> u64 #foreign libc "getauxval";
}

// The path of the main executable, which `c_executable_path` copies into `buffer` of `*size` bytes (0, or -1 with the size
// that is needed in `size`), and where the process's environment block (`environ`) is: Apple's libraries do not export
// the variable itself.
#if OS == .MACOS || OS == .IOS {
    c_executable_path :: (buffer: *u8, size: *u32) -> s32 #foreign libc "_NSGetExecutablePath";
    c_environment_location :: () -> ***u8 #foreign libc "_NSGetEnviron";
}

// Fills `length` bytes of `buffer` (at most 256) with random bytes from the system; 0, or -1 with `errno` set.
#if OS == .LINUX || OS == .MACOS {
    c_getentropy :: (buffer: *void, length: C_Size) -> s32 #foreign libc "getentropy";
}

c_abort :: () #foreign libc "abort"; @Exits

// Ends the process with `status` after the C library's exit handlers run.
c_exit :: (status: s32) #foreign libc "exit"; @Exits

// The text for an `errno` value, in storage the C library owns.
c_strerror :: (error: s32) -> *u8 #foreign libc "strerror";

// The value of the environment variable `name` (a zero-terminated string), or null when it is not set.
c_getenv :: (name: *u8) -> *u8 #foreign libc "getenv";

// The calling thread's `errno`; read or set it through the pointer.
#if OS == .MACOS || OS == .IOS {
    c_errno_address :: () -> *s32 #foreign libc "__error";
} else #if OS == .ANDROID {
    // Bionic has no `__errno_location`.
    c_errno_address :: () -> *s32 #foreign libc "__errno";
} else #if OS == .WINDOWS {
    c_errno_address :: () -> *s32 #foreign libc "_errno";
} else {
    c_errno_address :: () -> *s32 #foreign libc "__errno_location";
}

#if OS != .WINDOWS {
    // Read up to `count` bytes into `data` from `fd`; the count read, 0 at the end, or -1.
    c_read :: inline (fd: s32, data: *void, count: u64) -> s64 #no_context {
        return read(fd, data, cast,trunc(C_Size) count);
    }

    // Close `fd`; 0, or -1 with `errno` set.
    c_close :: (fd: s32) -> s32 #foreign libc "close"; @FreesArgument

    // Write up to `count` bytes of `data` to `fd`; the count written, or -1.
    c_write :: inline (fd: s32, data: *void, count: u64) -> s64 #no_context {
        return write(fd, data, cast,trunc(C_Size) count);
    }
}

#if OS == .ANDROID {
    // Writes the zero-terminated `text` to the system log, which `adb logcat -s tag` shows. `priority` is 4 for info and
    // 6 for error. A program on Android has no console: the descriptors 1 and 2 lead nowhere that a person reads.
    c_android_log_write :: inline (priority: s32, tag: *u8, text: *u8) -> s32 #no_context {
        return android_log_write(priority, tag, text);
    }
}
