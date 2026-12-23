# Io_Uring

`Extensions/Io_Uring` is the Linux io_uring kernel interface and nothing more: the constants, enums and structs, the three system calls and a small `Ring` that maps the shared rings and keeps the head and tail protocol. It's a low-level binding like `POSIX` rather than an IO API (the [Io engine](io-engine.md) is built on it), for Linux 5.1 or later on x86-64 and arm64.

```jai
#import "Basic";
#import "File";
#import "POSIX";
Io_Uring :: #import "Extensions/Io_Uring";

main :: () {
    write_entire_file("data.txt", "read through the ring");
    fd := open("data.txt", O_RDONLY);
    defer close(fd);

    ring: Io_Uring.Ring;
    if Io_Uring.ring_init(*ring, 64) < 0 { print("no io_uring here\n"); return; }
    defer Io_Uring.ring_deinit(*ring);

    buffer: [64] u8;
    sqe := Io_Uring.get_sqe(*ring);                   // zeroed; null when full
    Io_Uring.prep_rw(sqe, .READ, fd, buffer.data, cast(u32) buffer.count, 0);
    sqe.user_data = 7;
    Io_Uring.submit_and_wait(*ring, 1);

    cqe: *Io_Uring.io_uring_cqe;
    Io_Uring.wait_cqe(*ring, *cqe);                   // cqe.res: bytes read, or -errno
    print("% % %\n", cqe.user_data, cqe.res, string.{ cqe.res, buffer.data });
    Io_Uring.cqe_seen(*ring, cqe);
}
```

```text
7 21 read through the ring
```

`ring_init` maps the submission ring, completion ring and SQE array and returns 0 or the kernel's negative errno. Container seccomp profiles and `kernel.io_uring_disabled` make it return `-ENOSYS`, `-EPERM` or `-EACCES`, which means not available. `NO_MMAP`, `SQE_MIXED`, `CQE_MIXED` and `SQ_REWIND` return `-EINVAL`, so use the raw system calls for those. With `IORING_SETUP_SQE128` cast `get_sqe`'s result to `io_uring_sqe128`, and with `CQE32` the cqe to `io_uring_cqe32`. Indices the kernel advances are read with `atomic_load` and yours written with `atomic_store`, and nothing locks, so one thread uses a `Ring` at a time.

`bindings.jai` is generated from the pinned `linux/io_uring.h` (`python3 tools/bindings/generator/generate.py --module Io_Uring`): macros become constants, enums drop their shared prefix (`io_uring_op.WRITE`), unnamed records inside a record are reached with `using`, structs keep the kernel's layout and `#assert`s pin sizes and offsets. `syscalls.jai` has the raw calls, which return a negative errno on failure, and `ring.jai` the `Ring`.
