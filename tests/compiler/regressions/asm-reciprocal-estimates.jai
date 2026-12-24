// test: only(.X64, reason = "x86-64 `#asm`")
// The SSE reciprocal and reciprocal square root instructions, scalar and packed. Hardware returns an
// estimate that is within 1.5 * 2^-12 of the true value, so the checks allow a relative error of 0.1%.
#import "Basic";

fail :: (code: int, what: string) {
    print("FAIL %: %\n", code, what);
    exit(cast(s32) code);
}

near :: (got: float32, want: float32) -> bool {
    difference := got - want;
    if difference < 0 difference = -difference;
    return difference <= want * 0.001;
}

main :: () {
    values := float32.[4, 16, 64, 256];
    px := values.data;

    // Scalar, legacy form: lane 0 comes from the source, the other lanes stay as the destination had them.
    {
        out := float32.[100, 7, 8, 9];
        po := out.data;

        #asm {
            movups.x v:, [po];
            rsqrtss v, [px];
            movups.x [po], v;
        }

        if !near(out[0], 0.5) || out[1] != 7 || out[2] != 8 || out[3] != 9 fail(1, "rsqrtss");
    }

    {
        out := float32.[100, 7, 8, 9];
        po := out.data;

        #asm {
            movups.x v:, [po];
            rcpss v, [px];
            movups.x [po], v;
        }

        if !near(out[0], 0.25) || out[1] != 7 || out[2] != 8 || out[3] != 9 fail(2, "rcpss");
    }

    // A fresh destination register.
    {
        x: float32 = 25;
        px1 := *x;

        #asm SSE {
            rsqrtss r:, [px1];
            movss [px1], r;
        }

        if !near(x, 0.2) fail(3, "rsqrtss into a new register");
    }

    // Scalar, three-operand form: the other lanes come from the first source.
    {
        upper := float32.[100, 7, 8, 9];
        out: [4] float32;
        pu, po := upper.data, out.data;

        #asm AVX {
            movups.x a:, [pu];
            rsqrtss.x b:, a, [px];
            movups.x [po], b;
        }

        if !near(out[0], 0.5) || out[1] != 7 || out[2] != 8 || out[3] != 9 fail(4, "rsqrtss, three operands");
    }

    // Packed.
    {
        out: [4] float32;
        po := out.data;

        #asm {
            rsqrtps.x v:, [px];
            movups.x [po], v;
        }

        if !near(out[0], 0.5) || !near(out[1], 0.25) || !near(out[2], 0.125) || !near(out[3], 0.0625) fail(5, "rsqrtps");

        #asm {
            rcpps.x v:, [px];
            movups.x [po], v;
        }

        if !near(out[0], 0.25) || !near(out[1], 0.0625) || !near(out[2], 0.015625) || !near(out[3], 0.00390625) fail(6, "rcpps");
    }

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Ours: x86 instruction results from the CPU definitions, lowered by jaic's #asm backend
