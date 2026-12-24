// test: only(.X64, reason = "x86-64 `#asm`")
// EVEX decorations in #asm: `[mem]!` broadcast, `!z`/`!u` rounding, and `&*` masking.
#import "Basic";
#import "Machine_X64";

fail :: (what: string) {
    print("FAIL: %\n", what);
    exit(1);
}

main :: () {
    if !check_feature(get_cpu_info().feature_leaves, .AVX512F) {
        print("skip: the processor has no AVX-512\n");
        return;
    }

    array: [16] s32;
    ap := array.data;
    value: float = 127.53;
    vp := *value;

    #asm AVX512F {
        cvtps2dq v1:, [vp]!;
        movdqu [ap], v1;
    }

    for array if it != 128 fail("broadcast + round to nearest");

    #asm AVX512F {
        broadcastss v2:, [vp];
        cvtps2dq v3:, v2 !z;
        movdqu [ap], v3;
    }

    for array if it != 127 fail("truncate");

    #asm AVX512F {
        broadcastss v2:, [vp];
        cvtps2dq v3:, v2 !u;
        movdqu [ap], v3;
    }

    for array if it != 128 fail("round up");

    #asm AVX512F {
        mov init:, 0b0101_0101_0101_0101;
        kmovw mask:, init;
        broadcastss v4:, [vp];
        cvtps2dq v5: &* mask, v4 !z;
        movdqu [ap], v5;
    }

    for array {
        if it_index % 2 == 0 {
            if it != 127 fail("masked lane");
        } else {
            if it != 0 fail("zeroed lane");
        }
    }

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Ours: x86 instruction results from the CPU definitions, lowered by jaic's #asm backend
