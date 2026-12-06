// An untyped float constant with no type from its context is a float64, however few digits it has.
// A context that asks for float32 gives it that type, and so does declaring a variable from it.
#import "Basic";
#import "Math";

PLAIN :: 0.5;
TYPED: float32 : 0.5;

identity :: (v: $T) -> T {
    return v;
}

width :: (v: float32) -> int {
    return 32;
}

width :: (v: float64) -> int {
    return 64;
}

takes32 :: (v: float32) -> float32 {
    return v;
}

main :: () {
    // `$T` arguments, `Any`, and constants. A variable declared from one is float32.
    assert(type_of(1.5) == float64);
    assert(type_of(identity(1.5)) == float64);
    assert(type_of(PLAIN) == float64);
    assert(type_of(TYPED) == float32);

    any: Any = 1.5;

    assert(any.type == type_info(float64));

    local := 2.5;

    assert(type_of(local) == float32);

    // An integer meeting an untyped constant becomes the float the context expects.
    n := 7;
    wide := n * 0.5;
    narrow: float32 = n * 0.5;

    assert(type_of(n * 0.5) == float64);
    assert(type_of(wide) == float32);
    assert(narrow == 3.5);

    values: [4] float32;

    for 0..3 {
        values[it] = (it - 1.25) * 0.5;
    }

    assert(values[3] == 0.875);

    // Between float overloads, a literal float32 holds as written prefers the float32 one.
    assert(width(2.5) == 32);
    assert(width(0.1) == 32);
    assert(width(1.2345678901234) == 64);
    assert(takes32(0.25) == 0.25);

    // The parameter of the only procedure called gives an argument its float type.
    assert(takes32(n * 14.0) == 98);
    assert(takes32(v = n / 4.0) == 1.75);

    // A typed argument binds `$T` before an untyped constant, whichever comes first.
    x: float32 = 2.5;
    count: s16 = 4;

    assert(type_of(max(0.0, x)) == float32);
    assert(type_of(max(x, 0.0)) == float32);
    assert(type_of(max(0, count)) == s16);
    assert(max(10.0, x) == 10);
    assert(type_of(max(0.0, 1.0)) == float64);
    assert(type_of(max(0, 1)) == s64);

    print("ok\n");
}
