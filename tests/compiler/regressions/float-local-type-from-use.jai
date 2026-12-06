// A local declared from an untyped float constant takes the float type its first use asks for.
// With no such use it keeps the type its literal gives it.
#import "Basic";

takes32 :: (v: float32) -> float32 {
    return v;
}

takes64 :: (v: float64) -> float64 {
    return v;
}

returns64 :: () -> float64 {
    r := 0.1;
    return r;
}

identity :: (v: $T) -> T {
    return v;
}

width :: (v: float32) -> int {
    return 32;
}

width :: (v: float64) -> int {
    return 64;
}

argument :: () {
    // Enough digits that it is float64 until a use asks for float32.
    narrow := 7.89012345;

    takes32(narrow);
    assert(type_of(narrow) == float32);

    // Short enough for float32, so it is float32 until a use asks for float64.
    wide := 0.1;

    assert(takes64(wide) == 0.1);
    assert(type_of(wide) == float64);
}

assignment :: () {
    source: float64 = 0.1;
    target := 0.25;

    target = source;
    assert(type_of(target) == float64);

    sink: float64;

    kept := 0.1;

    sink = kept;
    assert(sink == 0.1);
    assert(type_of(kept) == float64);
}

declared :: () {
    kept := 0.1;
    copy: float64 = kept;

    assert(copy == 0.1);
}

returned :: () {
    assert(returns64() == 0.1);
}

arithmetic :: () {
    big: float64 = 2;
    m := 0.1;
    s := m * big;

    assert(type_of(m) == float64);
    assert(s == 0.2);

    c := 0.1;

    assert(c < big);
    assert(type_of(c) == float64);

    single: float32 = 2;
    d := 7.89012345;

    assert(d > single);
    assert(type_of(d) == float32);

    // A literal beside the local asks for nothing.
    plain := 0.5;
    plain = plain * 2.0 + 1.0;
    assert(type_of(plain) == float32);
}

precise :: () {
    // A constant with more digits than float32 holds is never made a float32 by its uses.
    pi := 7.89012345678901;
    single: float32 = 1;

    assert(pi > single);
    assert(type_of(pi) == float64);
}

no_use :: () {
    short := 1.0;
    long := 1.2345678901;

    assert(type_of(short) == float32);
    assert(type_of(long) == float64);
}

later_uses :: () {
    // The first use decides; a later use that needs another type converts as it would for any
    // other variable, here by widening.
    k := 0.5;

    takes32(k);
    takes64(k);
    assert(type_of(k) == float32);
}

nested :: () {
    n := 0.1;
    total: float64;

    for 0..2 {
        if it > 0 {
            while total < 1 {
                total += takes64(n);
            }
        }
    }

    assert(type_of(n) == float64);
    assert(total >= 1);
}

address :: () {
    // Taking the address fixes the type: it is what the pointer points to from then on.
    q := 0.1;
    p := *q;

    takes64(q);
    assert(type_of(q) == float32);
    assert(type_of(p) == *float32);
}

generic :: () {
    // A `$T` parameter takes the type the local has; it asks for none.
    g := 0.1;
    h := identity(g);

    takes64(g);
    assert(type_of(g) == float64);
    assert(type_of(h) == float64);

    only := 7.89012345678901;

    identity(only);
    assert(type_of(only) == float64);
}

overloaded :: () {
    // With several overloads the call asks for nothing: the local's own type picks one.
    long := 7.89012345678901;
    short := 1.5;

    assert(width(long) == 64);
    assert(width(short) == 32);
    assert(type_of(long) == float64);
    assert(type_of(short) == float32);
}

main :: () {
    argument();
    assignment();
    declared();
    returned();
    arithmetic();
    precise();
    no_use();
    later_uses();
    nested();
    address();
    generic();
    overloaded();
    print("ok\n");
}
