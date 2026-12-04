// C types and constants for the POSIX crash handler: the signal numbers it reports, the argument
// records of an `SA_SIGINFO` handler, and the saved-thread-state records it can be given.
// Layouts follow the 64-bit `<signal.h>` and `<sys/ucontext.h>` of each system.

// The C `size_t`.
// Sources: [@arjenwitteveen/jai-midi, platforms/bindings/linux.jai:1359]
size_t :: u64;
// The C `clock_t`.
clock_t :: s64;

libc :: #system_library "libc";
// The library that provides `backtrace`, which is part of libc.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:25]
libexecinfo :: libc;

// The signal sent by the quit key.
SIGQUIT :: 3;
// The signal sent for an illegal instruction.
SIGILL :: 4;
// The signal sent for a breakpoint or trace trap.
SIGTRAP :: 5;
// The signal sent by `abort`.
SIGABRT :: 6;
// The signal sent for an arithmetic error such as a division by zero.
SIGFPE :: 8;
// The signal sent for an invalid memory access.
SIGSEGV :: 11;

// `sa_flags` for the handler: SA_SIGINFO, SA_ONSTACK and SA_RESTART, plus SA_NODEFER on Linux.
#if OS == .LINUX {
    // The signal sent for a bus error, on Linux.
    SIGBUS :: 7;
    // The `sa_flags` of the handler on Linux.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    SA_RESTART_ONSTACK_SIGINFO :: 0x18000004;
} else {
    // The signal sent for a bus error, on macOS.
    SIGBUS :: 10;
    // The `sa_flags` of the handler on macOS.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    SA_RESTART_ONSTACK_SIGINFO :: 0x0043;
}

// The value that goes with a signal: an integer or a pointer.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:25]
sigval_t :: union {
    sival_int: s32;
    sival_ptr: *void;
}

// How a signal is handled: the handler, the signals blocked while it runs, and flags.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:25]
sigaction_t :: struct {
    sa_sigaction: (sig: s32, info: *siginfo_t, p: *void) #c_call;
    sa_mask: sigset_t;
    sa_flags: s32;

    #if OS == .LINUX then sa_restorer: () #c_call;
}

#if OS == .LINUX {
    // 1024 bits of signal mask.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:44:09]
    sigset_t :: struct {
        __val: [16] u64;
    }

    // The leading fields of the kernel's siginfo; `si_addr` follows 4 bytes of padding.
    siginfo_t :: struct {
        si_signo: s32;
        si_errno: s32;
        si_code: s32;
        __pad0: s32;
        si_addr: *void;
    }

    // x86-64 layout up to the general registers.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    ucontext_t :: struct {
        uc_flags: u64;
        uc_link: *ucontext_t;
        ss_sp: *void;
        ss_flags: s32;
        ss_size: size_t;
        gregs: [23] s64;
    }
}

#if OS == .MACOS {
    // A set of signals.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:44:09]
    sigset_t :: u32;

    // What the system tells a signal handler: the signal, why it was sent, who sent it and the
    // faulting address.
    siginfo_t :: struct {
        si_signo: s32;
        si_errno: s32;
        si_code: s32;
        si_pid: s32;
        si_uid: u32;
        si_status: s32;
        si_addr: *void;
    }

    // The stack a signal handler runs on: its start, size and flags.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:20], [@jblow-stream-2022-01-01-making-value-people, 0:22:24]
    stack_t :: struct {
        ss_sp: *void;
        ss_size: u64;
        ss_flags: s32;
    }

    // The x86-64 thread-state records of `<mach/i386/_structs.h>`, kept as plain storage of the
    // right size; only the general registers are laid out.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    x64_exception_state64_t_STUB :: [16] u8;
    // The floating-point thread state, kept as bytes of the right size.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    x64_float_state64_t_STUB :: [524] u8;

    // The general registers of the thread state.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    x64_thread_state64_t_STUB :: struct {
        gregs: [21] s64;
    }

    // The machine context of a signal: the exception, general register and floating-point states.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    mcontext_t :: struct {
        __es: x64_exception_state64_t_STUB;
        __ss: x64_thread_state64_t_STUB;
        __fs: x64_float_state64_t_STUB;
        padding: [4] u8;
    }

    // The context a signal interrupted: its stack, signal mask and machine context.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:16]
    ucontext_t :: struct {
        uc_onstack: s32;
        uc_sigmask: sigset_t;
        uc_stack: stack_t;
        uc_link: *ucontext_t;
        uc_mcsize: u64;
        uc_mcontext: *mcontext_t;
    }
}
