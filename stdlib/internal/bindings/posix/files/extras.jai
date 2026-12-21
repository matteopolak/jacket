// Written by hand beside the generated declarations: the directory-entry and file-mode helpers the headers define as
// macros, the system-call number bases of macOS, and `pipe` until the
// parts of macOS and Android are regenerated.

#scope_file
#import "internal/bindings/posix/types";

libc :: #library,system "c"; @native(external)
#scope_export

#if OS == .MACOS || OS == .IOS {
    SYSCALL_MACH_BASE :: 0x1000000;
}

#if OS == .MACOS || OS == .IOS {
    SYSCALL_UNIX_BASE :: 0x2000000;
}

DTTOIF :: inline (dirtype: mode_t) -> mode_t {
    return dirtype << 12;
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

#if OS != .LINUX {
    // Creates a pipe: `fds[0]` is its read end and `fds[1]` its write end. The generated parts of macOS and Android
    // declare it once they are regenerated on the Mac; Linux's already does.
    pipe :: (fds: *[2] s32) -> s32 #foreign libc;
}
