// A float literal takes the float type it is declared with or cast to, rounding to it; a literal
// outside the float32 range stays float64 when nothing asks for float32. Explicit casts permit rounding.
#import "Basic";

PI_LONG :: 3.14159265358979;

main :: () {
    a := cast(float32) 12342345234.0;
    c: float32 = 16777216.0;
    contextual: float32 = 0.12345678;
    small_contextual: float32 = 0.000000001;
    huge := 1.0e39;

    #assert type_of(a) == float32;
    #assert type_of(c) == float32;
    #assert type_of(huge) == float64;
    #assert type_of(PI_LONG) == float64;
    #assert type_of(contextual) == float32;
    #assert type_of(small_contextual) == float32;
    f: float32 = 2;
    g := f * cast(float32) PI_LONG;

    #assert type_of(g) == float32;
    h: float32 = cast(float32) PI_LONG;

    // The represented value, checked without any formatting.
    assert(cast(float64) a == 12342345728.0);
    assert(c == 16777216.0);
    assert(cast(float64) h != PI_LONG, "the cast rounded to float32");

    big: float64 = 1.0e20;
    wide: float64 = 1.0e20;

    assert(wide == big);
    assert(cast(float32) 1.0e39 > 3.0e38, "an explicit cast rounds to infinity");

    print("ok\n");
}
// Ours: jaic's rules for untyped float constants (docs/spec/extensions/float-constant-extensions.md)
