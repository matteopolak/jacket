// State of the Windows crash report that its installer and its exception filter share.
#assert OS == .WINDOWS;

// The size in bytes of a thread context record (`CONTEXT` of `winnt.h`) on the target CPU.
#if CPU == .ARM64 {
    CONTEXT_BYTES :: 912;
} else {
    CONTEXT_BYTES :: 1232;
}

// The context copied at the last exception, filled by the exception filter.
saved_context: [CONTEXT_BYTES] u8 #align 32;

// Whether the symbol handler has been initialized.
symbols_ready := false;

// The pseudo-handle of the running process, which `GetCurrentProcess` returns.
own_process := cast(*void) -1;
