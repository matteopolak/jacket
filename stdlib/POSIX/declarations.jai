// The operations every system shares. The declarations in declarations/linux-*.jai, declarations/android-*.jai and
// declarations/macos-*.jai are generated from the systems' headers by tools/bindings/native/generate.py
// (docs/tools/native-bindings.md).

#scope_file
U128 :: [2] u64;

#if OS == .MACOS || OS == .IOS {
    binding_errno_address :: () -> *s32 #foreign libc "__error";
} else #if OS == .ANDROID {
    binding_errno_address :: () -> *s32 #foreign libc "__errno";
} else {
    binding_errno_address :: () -> *s32 #foreign libc "__errno_location";
}

libc :: #library,system "c"; @native(external)
libdl :: #library,system "dl"; @native(external)
libpthread :: #library,system "pthread"; @native(external)
librt :: #library,system "librt"; @native(external)
#scope_export

// Types and layouts

// Callback and opaque types

OS_Error_Code :: #type,isa s32;

// Aliases and constants

off_t :: s64;

#if ARCHITECTURE != .ARM && ARCHITECTURE != .X86 {
    size_t :: u64;
    ssize_t :: s64;
} else {
    size_t :: u32;
    ssize_t :: s32;
}

#if OS == .MACOS {
    SYSCALL_MACH_BASE :: 0x1000000;
}

#if OS == .MACOS {
    SYSCALL_UNIX_BASE :: 0x2000000;
}

// Native storage

// Native entry points

strsignal :: (sig: s32) -> *u8 #foreign libc;

// Convenience operations

DTTOIF :: inline (dirtype: mode_t) -> mode_t {
    return dirtype << 12;
}

errno :: inline () -> OS_Error_Code #no_context {
    return cast(OS_Error_Code) binding_errno_address().*;
}

IFTODT :: inline (mode: mode_t) -> mode_t {
    return (mode & S_IFMT) >> 12;
}

S_ISBLK :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFBLK;
}

S_ISCHR :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFCHR;
}

S_ISDIR :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFDIR;
}

S_ISFIFO :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFIFO;
}

S_ISLNK :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFLNK;
}

S_ISREG :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFREG;
}

S_ISSOCK :: inline (mode: mode_t) -> bool {
    return (mode & S_IFMT) == S_IFSOCK;
}

set_errno :: inline (value: OS_Error_Code) #no_context {
    binding_errno_address().* = cast(s32) value;
}

#if OS == .LINUX || OS == .ANDROID {
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .MACOS {
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS {
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFCONTINUED :: inline (status: s32) -> bool {
        return status == 0xffff;
    }
}

#if OS == .MACOS {
    WIFCONTINUED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) == 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .MACOS {
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .MACOS {
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 255) == 127;
    }
}

#if OS == .MACOS {
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) != 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WSTOPSIG :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS {
    WSTOPSIG :: inline (status: s32) -> s32 {
        return status >> 8;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}

#if OS == .MACOS {
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}

// Each platform's own declarations, parsed only when compiling for it. On Linux this is the `core` file of each CPU
// (the rest is `declarations-extended.jai`, loaded by `internal/bindings/posix-api`).
#if OS == .LINUX && CPU == .X64 {
    #load "declarations/linux-x64-core.jai";
}

#if OS == .LINUX && CPU == .ARM64 {
    #load "declarations/linux-arm64-core.jai";
}

#if OS == .LINUX && ARCHITECTURE == .X86 {
    #load "declarations/linux-x86-core.jai";
}

#if OS == .LINUX && ARCHITECTURE == .ARM {
    #load "declarations/linux-arm-core.jai";
}

#if OS == .LINUX && ARCHITECTURE == .POWERPC64 {
    #load "declarations/linux-powerpc64-core.jai";
}

#if OS == .LINUX && ARCHITECTURE == .S390X {
    #load "declarations/linux-s390x-core.jai";
}

#if OS == .ANDROID && CPU == .ARM64 {
    #load "declarations/android-arm64.jai";
}

#if OS == .ANDROID && CPU == .X64 {
    #load "declarations/android-x64.jai";
}

#if OS == .MACOS && CPU == .ARM64 {
    #load "declarations/macos-arm64.jai";
}

#if OS == .MACOS && CPU == .X64 {
    #load "declarations/macos-x64.jai";
}

#load "helpers.jai";
