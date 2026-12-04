// Windows records used by the crash handler: the thread context, the exception records the system
// passes to the filter, and the DbgHelp stack frame. Layouts follow `winnt.h` and `dbghelp.h`.

// The context saved at the last exception, filled by `handle_exception`.
windows_context: CONTEXT #align 32;

// Whether the symbol handler has been initialized.
symbols_initialized := false;

// The pseudo-handle `GetCurrentProcess` returns.
CurrentProcess := cast(*void) -1;

#if CPU == .ARM64 {
    // The ARM64 context (912 bytes, 16-byte aligned) of `winnt.h`'s `ARM64_NT_CONTEXT`. Only the
    // registers the handler reads are named; the vector registers and debug state are padding.
    //
    // Offsets: Fp 240, Lr 248, Sp 256, Pc 264.
    CONTEXT :: struct {
        using members: struct {
            before_fp: [240] u8 #align 16 = ---; // ContextFlags, Cpsr, X0..X28
            Fp: u64;
            Lr: u64;
            Sp: u64;
            Pc: u64;
        }

        padding: [912 - size_of(type_of(members))] u8 = ---; // V0..V31, Fpcr, Fpsr, debug registers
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
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:05], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:44:20]
ADDRESS64 :: struct {
    Offset: u64;
    Segment: u16;
    Mode: s32; // AddrMode: 0 = 16:16, 1 = 16:32, 2 = real, 3 = flat
}

// 264 bytes in all; the fields after `AddrStack` (AddrBStore, FuncTableEntry, Params, Far, Virtual,
// Reserved, KdHelp) are not used here.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:05]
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
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:05]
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
// Sources: [@yasinkaraaslan/gaco, Gaco/backends/d3d11.jai:1533]
EXCEPTION_POINTERS :: struct {
    ExceptionRecord: *EXCEPTION_RECORD;
    ContextRecord: *CONTEXT;
}

#scope_file
#if OS == .WINDOWS && CPU == .ARM64 Windows :: #import "Windows";
