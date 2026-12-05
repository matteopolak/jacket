// Byte-copying helpers. `copy` is the one to use.

#module_parameters(
    // Adds `copy_0` and the other numbered copies. Each copies as `copy` does.
    with_candidates := false,
    // Adds the unrolled fixed-size copies, such as `copy_128`.
    with_unwraps := false
);

#if with_candidates {
    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:46:31]
    copy_0 :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:49:15]
    copy_13_sse_1024 :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:46:31]
    copy_1_u64 :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:45:28]
    copy_20_avx_256 :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:40:16], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 4:30:01]
    copy_3_u64_256 :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    // Copies `count` bytes as [copy] does; the ranges may overlap.
    // Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 4:30:01], [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:09:38]
    copy_5_asm_rep :: (destination: *void, source: *void, count: s64) {
        copy(destination, source, count);
    }

    #scope_module
    // Whether the CPU supports AVX. It is `UNDETERMINED` until the first check.
    has_avx: enum {
        UNDETERMINED :: -1;
        NO;
        YES;
    } = .UNDETERMINED;
    #scope_export
}

#if with_unwraps {
    #if CPU == .X64 {}

    // Copies 16 bytes from `source` to `destination`; the ranges may overlap.
    copy_128 :: inline (destination: *void, source: *void) {
        copy(destination, source, 16);
    }

    // Copies 32 bytes from `source` to `destination`; the ranges may overlap.
    copy_256 :: inline (destination: *void, source: *void) {
        copy(destination, source, 32);
    }

    // Copies 128 bytes from `source` to `destination`; the ranges may overlap.
    sse_copy_1024 :: inline (destination: *void, source: *void) {
        copy(destination, source, 128);
    }

}

#scope_file
#load "memory.jai";
