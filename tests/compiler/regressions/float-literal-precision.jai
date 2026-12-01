// An untyped decimal literal is float64 whatever its digits, unless context types it. Only an
// exponent outside float32's range requires float64. Explicit casts permit rounding.
// rules: num.3 num.18
#import "Basic";

PI_LONG :: 3.14159265358979;

main :: () {
    a := 12342345234.0;
    b := 2.25193;
    c := 16777216.0;
    d := 1234567.0;
    e := 0.12345670;
    huge := 1.0e39;
    tiny := 1.0e-39;
    eight := 0.12345678;
    nine := 0.123456789;
    contextual: float32 = 0.12345678;
    small := 0.000000001;
    small_contextual: float32 = 0.000000001;
    precise: float32 = 0.123456789;

    #assert type_of(a) == float64;
    #assert type_of(b) == float64;
    #assert type_of(c) == float64;
    #assert type_of(d) == float64;
    #assert type_of(e) == float64;
    #assert type_of(huge) == float64;
    #assert type_of(tiny) == float64;
    #assert type_of(PI_LONG) == float64;
    #assert type_of(eight) == float64;
    #assert type_of(nine) == float64;
    #assert type_of(contextual) == float32;
    #assert type_of(small) == float64;
    #assert type_of(small_contextual) == float32;
    #assert type_of(precise) == float32;
    f: float32 = 2;
    g := f * PI_LONG;

    #assert type_of(g) == float32;
    h: float32 = cast(float32) PI_LONG;

    // Check the represented value independently of Basic's formatting policy.
    assert(cast(float64) c == 16777216.0);
    assert(a == 12342345234.0);

    big: float64 = 1.0e20;
    rounded := 1.0e20;

    assert(rounded == big);
    assert(tprint("%", h) == "3.141593");
    assert(tprint("%", cast(float32) 1.0e39) == "Inf"); // an explicit cast rounds to infinity

    print("ok\n");
}
