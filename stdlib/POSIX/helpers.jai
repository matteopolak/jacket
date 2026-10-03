// Written by hand beside the generated declarations: `kevent64` with a filter and flags that are enums, so a
// program writes `.filter = .READ` and `.flags = .ADD` instead of integers (the layout is the one of
// `struct kevent64_s` in the SDK's `sys/event.h`), and `pipe` with the array parameter the other systems have.

#if OS == .MACOS {
    // What an event is about; the values are the `EVFILT_` constants.
    Kevent_Filter :: enum s16 {
        READ :: -1;
        WRITE :: -2;
        AIO :: -3;
        VNODE :: -4;
        PROC :: -5;
        SIGNAL :: -6;
        TIMER :: -7;
        MACHPORT :: -8;
        FS :: -9;
        USER :: -10;
        VM :: -12;
        EXCEPT :: -15;
        LIO :: -19;
    }

    // How an event is registered and what it reports; the values are the `EV_` constants.
    Kevent_Flags :: enum_flags u16 {
        ADD :: 0x0001;
        DELETE :: 0x0002;
        ENABLE :: 0x0004;
        DISABLE :: 0x0008;
        ONESHOT :: 0x0010;
        CLEAR :: 0x0020;
        RECEIPT :: 0x0040;
        DISPATCH :: 0x0080;
        UDATA_SPECIFIC :: 0x0100;
        VANISHED :: 0x0200;
        FLAG0 :: 0x1000;
        FLAG1 :: 0x2000;
        ERROR :: 0x4000;
        EOF :: 0x8000;
    }

    // The filter-specific flags of a user event (`EVFILT_USER`); the values are the `NOTE_FF` and `NOTE_TRIGGER` constants.
    Kevent_Fflags :: enum_flags u32 {
        FFAND :: 0x40000000;
        FFOR :: 0x80000000;
        FFCOPY :: 0xc0000000;
        TRIGGER :: 0x01000000;
    }

    // One event for `kevent64`.
    Kevent64 :: struct {
        ident: u64;
        filter: Kevent_Filter;
        flags: Kevent_Flags;
        fflags: Kevent_Fflags;
        data: s64;
        udata: u64;
        ext: [2] u64;
    }

    // Registers the `nchanges` events of `changelist` and waits for up to `nevents` of them into `eventlist`,
    // for at most `timeout`; returns how many were stored, or -1 and sets `errno`.
    kevent64 :: (kq: s32, changelist: *Kevent64, nchanges: s32, eventlist: *Kevent64, nevents: s32, flags: u32, timeout: *timespec) -> s32 #foreign libc;

    // Creates a pipe: `fds[0]` is its read end and `fds[1]` its write end. The header writes the parameter as an
    // array of two, which the other systems keep.
    pipe :: (fds: *[2] s32) -> s32 #foreign libc;

    #scope_file
    libc :: #library,system "c"; @native(external)
    #scope_export
}

#if OS == .LINUX || OS == .ANDROID {
    // Creates a pipe: `fds[0]` is its read end and `fds[1]` its write end. The header writes the parameter as an
    // array of two, which the other systems keep.
    pipe :: (fds: *[2] s32) -> s32 #foreign libc;

    #scope_file
    libc :: #library,system "c"; @native(external)
    #scope_export
}
