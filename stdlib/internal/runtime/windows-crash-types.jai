// Windows records used by the crash handler: the thread context, the exception records the system
// passes to the filter, and the DbgHelp stack frame. Layouts follow `winnt.h` and `dbghelp.h`.

// The context saved at the last exception, filled by `handle_exception`.
windows_context: CONTEXT #align 32;

// Whether the symbol handler has been initialized.
symbols_initialized := false;

// The pseudo-handle `GetCurrentProcess` returns.
CurrentProcess := cast(*void) -1;

#if CPU == .ARM64 {
    // The SDK's ARM64 context (912 bytes, 16-byte aligned), including `Fp`, `Sp` and `Pc`.
    CONTEXT :: struct {
        using members: Windows.CONTEXT #align 16;
    }
} else {
    // The x64 context is 1232 bytes. Only the registers the handler reads are named; the rest of
    // the record (vector state) is padding.
    //
    // Offsets: Rsp 152, Rbp 160, Rip 248.
    CONTEXT :: struct {
        using members: struct {
            before_rax: [152] u8 = ---; // P1Home..P6Home, flags, segments, debug registers, Rax..Rbx
            Rsp: u64;
            Rbp: u64;
            other: [10] u64; // Rsi, Rdi, R8..R15
            Rip: u64;
        }

        padding: [1232 - size_of(type_of(members))] u8 = ---;
    }
}

// An address in the stack walker: an `Offset` and `Segment`, with the `Mode` that tells how to read
// it.
ADDRESS64 :: struct {
    Offset: u64;
    Segment: u16;
    Mode: s32; // AddrMode: 0 = 16:16, 1 = 16:32, 2 = real, 3 = flat
}

// 264 bytes in all; the fields after `AddrStack` (AddrBStore, FuncTableEntry, Params, Far, Virtual,
// Reserved, KdHelp) are not used here.
STACKFRAME64 :: struct {
    using members: struct {
        AddrPC: ADDRESS64;
        AddrReturn: ADDRESS64;
        AddrFrame: ADDRESS64;
        AddrStack: ADDRESS64;
    }

    padding: [264 - size_of(type_of(members))] u8;
}

// A description of an exception: its code, flags, the record it was chained from, its address and
// its parameters.
EXCEPTION_RECORD :: struct {
    ExceptionCode: u32;
    ExceptionFlags: u32;
    ExceptionRecord: *EXCEPTION_RECORD;
    ExceptionAddress: *void;
    NumberParameters: u32;
    ExceptionInformation: [15] u64;
}

// What an exception filter receives: the exception record and the context of the thread that raised
// it.
// Sources: [@code-431, Gaco/backends/d3d11.jai:1533]
EXCEPTION_POINTERS :: struct {
    ExceptionRecord: *EXCEPTION_RECORD;
    ContextRecord: *CONTEXT;
}

#scope_file
#if OS == .WINDOWS && CPU == .ARM64 Windows :: #import "Windows";
