// `cast,force` of a typed constant does what it does to a variable: it reinterprets bits between an
// integer and a float of one size and converts the value between sizes.
// Ours: a constant expression has the value it has at run time.
#import "Basic";

SMALL: s8 : -1;
WIDE: u64 : 3;
HALF: float : 0.5;
ONE: float64 : 1.0;
ONE_BITS: u32 : 0x3f80_0000;

SMALL_FLOAT :: cast,force(float32) SMALL;
WIDE_FLOAT :: cast,force(float32) WIDE;
HALF_INT :: cast,force(s64) HALF;
ONE_INT :: cast,force(s32) ONE;
SAME_SIZE :: cast,force(float32) ONE_BITS;
LITERAL :: cast,force(float32) 0x3f80_0000;

main :: () {
    small: s8 = -1;
    wide: u64 = 3;
    half: float = 0.5;
    one: float64 = 1.0;
    one_bits: u32 = 0x3f80_0000;

    assert(SMALL_FLOAT == cast,force(float32) small && SMALL_FLOAT == -1);
    assert(WIDE_FLOAT == cast,force(float32) wide && WIDE_FLOAT == 3);
    assert(HALF_INT == cast,force(s64) half);
    assert(ONE_INT == cast,force(s32) one);
    assert(SAME_SIZE == cast,force(float32) one_bits && SAME_SIZE == 1);
    assert(LITERAL == 1);
}
