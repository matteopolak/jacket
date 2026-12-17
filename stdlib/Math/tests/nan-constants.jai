#import "Extensions/Testing";
M :: #import "Math";

Bits32 :: union {
    f: float32;
    u: u32;
}

Bits64 :: union {
    f: float64;
    u: u64;
}

float32_nan_is_a_quiet_nan :: () {
    bits: Bits32;
    bits.f = M.FLOAT32_NAN;

    expect(M.isnan(M.FLOAT32_NAN));
    expect((bits.u & 0x00400000) != 0, "the quiet bit (bit 22) must be set");
    expect(bits.u == 0x7FC00000);
} @test

float64_nan_is_a_quiet_nan :: () {
    bits: Bits64;
    bits.f = M.FLOAT64_NAN;

    expect(M.isnan(M.FLOAT64_NAN));
    expect((bits.u & 0x0008000000000000) != 0, "the quiet bit (bit 51) must be set");
    expect(bits.u == 0x7FF8000000000000);
} @test
// Cites: [@acoto87/jai-modules, math-jai/math.jai:56], [@acoto87/jai-modules, math-jai/math.jai:106]
