// test: only(.X64, reason = "x86-64 `#asm`")
// A floating-point variable is a vector register in #asm: vector instructions read and write it
// (`addss x, y`) and movd/movq move its bits to and from an integer variable.
#import "Basic";

main :: () {
    x: float32 = 1.5;
    y: float32 = 2.25;

    #asm {
        addss x, y;
        mulss x, x;
    }

    assert(x == 14.0625);

    bits: u32;

    #asm {
        movd bits, x;
    }

    assert(bits == 0x41610000);

    z: float32;

    #asm {
        movd z, bits;
        addss z, y;
    }

    assert(z == 16.3125);

    d: float64 = -0.5;
    wide: u64;

    #asm {
        movq wide, d;
    }

    assert(wide == 0xbfe0000000000000);
    e: float64;

    #asm {
        movq e, wide;
        sqrtsd e, e;
    }

    assert(e != e);

    // A float variable in a vector instruction and an integer variable in a conversion.
    n: s32 = 7;
    f: float32;

    #asm {
        cvtsi2ss f, n;
        addss f, f;
    }

    assert(f == 14);
    m: s32;

    #asm {
        cvttss2si m, f;
    }

    assert(m == 14);

    // `movd` from one float variable to another, or to a vector register, takes the low 32
    // bits and clears the rest.
    same: float32 = 2.5;
    low: float32;
    lanes: [4] u32;

    #asm {
        movd v:, same;
        movd low, v;
        movd v, v;
        movdqu [lanes.data], v;
    }

    assert(low == 2.5);
    assert(lanes[0] == 0x40200000 && lanes[1] == 0 && lanes[2] == 0 && lanes[3] == 0);

    #asm AVX {
        pcmpeqd.x w:, w, w;
        movd w, same;
        movdqu.x [lanes.data], w;
    }

    assert(lanes[0] == 0x40200000 && lanes[1] == 0 && lanes[2] == 0 && lanes[3] == 0);

    // An instruction of one size needs no suffix.
    control: u32;
    at := *control;

    #asm { stmxcsr [at]; ldmxcsr [at]; }

    assert(control != 0);
    print("ok\n");
}
// Cites: [@the-audio-programmer-2023-06-15-chowdsp-coding-livestream-14-simd-from, 1:28:10], [@jblow-stream-2022-05-07-late-night-apollo-time, 1:16:35]
