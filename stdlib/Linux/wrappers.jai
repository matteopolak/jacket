// Binding names written by hand beside the generated declarations: the typed epoll operation, the inotify setup call
// that takes its flags, and the io_uring system calls, which have no C library wrapper. They use the system call
// numbers POSIX declares for the CPU.

#scope_file
#import "POSIX";

Posix_Poll :: #import "internal/bindings/posix/poll";
#scope_export

// The operation of [epoll_ctl]; POSIX declares the same values as `EPOLL_CTL_` constants.
Epoll_Ctl :: enum s32 {
    ADD :: 1;
    DEL :: 2;
    MOD :: 3;
}

// Adds, changes or removes `fd` in the epoll set `epfd`; returns 0, or -1 with `errno` set.
epoll_ctl :: inline (epfd: s32, op: Epoll_Ctl, fd: s32, event: *epoll_event) -> s32 {
    return Posix_Poll.epoll_ctl(epfd, cast(s32) op, fd, event);
}

// Creates an inotify instance with `flags` (`IN_NONBLOCK`, `IN_CLOEXEC`); returns its descriptor, or -1 with `errno` set.
inotify_init :: inline (flags: s32) -> s32 {
    return Posix_Poll.inotify_init1(flags);
}

// Creates an io_uring of `entries` submission entries and fills in `p`; returns its descriptor, or -1 with `errno` set.
io_uring_setup :: inline (entries: u32, p: *io_uring_params) -> s32 {
    return cast(s32) syscall(SYS_io_uring_setup, entries, p);
}

// Submits `to_submit` entries and waits for `min_complete` completions; returns what the kernel does, or -1 with `errno` set.
io_uring_enter :: inline (fd: s32, to_submit: u32, min_complete: u32, flags: u32) -> s32 {
    return cast(s32) syscall(SYS_io_uring_enter, fd, to_submit, min_complete, flags, null, 8);
}

// The same, with a signal mask to apply while waiting.
io_uring_enter :: inline (fd: s32, to_submit: u32, min_complete: u32, flags: u32, sig: *sigset_t) -> s32 {
    return cast(s32) syscall(SYS_io_uring_enter, fd, to_submit, min_complete, flags, sig, 8);
}

// The same, with the extended argument `IORING_ENTER_EXT_ARG` selects.
io_uring_enter :: inline (fd: s32, to_submit: u32, min_complete: u32, flags: u32, arg: *io_uring_getevents_arg) -> s32 {
    return cast(s32) syscall(SYS_io_uring_enter, fd, to_submit, min_complete, flags, arg, size_of(io_uring_getevents_arg));
}

// Registers the resources `opcode` names (`IORING_REGISTER_*`) with the ring; returns what the kernel does, or -1 with `errno` set.
io_uring_register :: inline (fd: s32, opcode: u32, arg: *void, nr_args: u32) -> s32 {
    return cast(s32) syscall(SYS_io_uring_register, fd, opcode, arg, nr_args);
}
