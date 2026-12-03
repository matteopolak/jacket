// C types and constants for the POSIX crash handler: the signal numbers it reports, the argument
// records of an `SA_SIGINFO` handler, and the saved-thread-state records it can be given.
// Layouts follow the 64-bit `<signal.h>` and `<sys/ucontext.h>` of each system.

size_t :: u64;
clock_t :: s64;

libc :: #system_library "libc";
libexecinfo :: libc;

SIGQUIT :: 3;
SIGILL :: 4;
SIGTRAP :: 5;
SIGABRT :: 6;
SIGFPE :: 8;
SIGSEGV :: 11;

// `sa_flags` for the handler: SA_SIGINFO, SA_ONSTACK and SA_RESTART, plus SA_NODEFER on Linux.
#if OS == .LINUX {
    SIGBUS :: 7;
    SA_RESTART_ONSTACK_SIGINFO :: 0x18000004;
} else {
    SIGBUS :: 10;
    SA_RESTART_ONSTACK_SIGINFO :: 0x0043;
}

sigval_t :: union {
    sival_int: s32;
    sival_ptr: *void;
}

sigaction_t :: struct {
    sa_sigaction: (sig: s32, info: *siginfo_t, p: *void) #c_call;
    sa_mask: sigset_t;
    sa_flags: s32;

    #if OS == .LINUX then sa_restorer: () #c_call;
}

#if OS == .LINUX {
    // 1024 bits of signal mask.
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
    sigset_t :: u32;

    siginfo_t :: struct {
        si_signo: s32;
        si_errno: s32;
        si_code: s32;
        si_pid: s32;
        si_uid: u32;
        si_status: s32;
        si_addr: *void;
    }

    stack_t :: struct {
        ss_sp: *void;
        ss_size: u64;
        ss_flags: s32;
    }

    // The x86-64 thread-state records of `<mach/i386/_structs.h>`, kept as plain storage of the
    // right size; only the general registers are laid out.
    x64_exception_state64_t_STUB :: [16] u8;
    x64_float_state64_t_STUB :: [524] u8;

    x64_thread_state64_t_STUB :: struct {
        gregs: [21] s64;
    }

    mcontext_t :: struct {
        __es: x64_exception_state64_t_STUB;
        __ss: x64_thread_state64_t_STUB;
        __fs: x64_float_state64_t_STUB;
        padding: [4] u8;
    }

    ucontext_t :: struct {
        uc_onstack: s32;
        uc_sigmask: sigset_t;
        uc_stack: stack_t;
        uc_link: *ucontext_t;
        uc_mcsize: u64;
        uc_mcontext: *mcontext_t;
    }
}
