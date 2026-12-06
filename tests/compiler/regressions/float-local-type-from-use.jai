// A local declared from an untyped float constant is a float64, unless its uses resolve it to
// float32: every use that asks for a type asks for float32.
#import "Basic";

takes32 :: (v: float32) -> float32 {
    return v;
}

edit32 :: (v: *float32) {
    v.* += 1;
}

takes64 :: (v: float64) -> float64 {
    return v;
}

returns32 :: () -> float32 {
    r := 0.5;
    r += 0.25;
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
    x := 0.5;

    takes32(x);
    assert(type_of(x) == float32);

    // Whatever the digit count, a constant is a float64 until its uses say otherwise.
    wide := 0.1;

    assert(takes64(wide) == 0.1);
    assert(type_of(wide) == float64);

    several := 0.25;

    takes32(several);
    takes32(several);
    assert(type_of(several) == float32);
}

assignment :: () {
    source: float64 = 0.1;
    target := 0.25;

    target = source;
    assert(type_of(target) == float64);

    single: float32 = 2;
    narrow := 0.25;

    narrow = single;
    assert(type_of(narrow) == float32);
}

declared :: () {
    kept := 0.5;
    copy: float32 = kept;

    assert(copy == 0.5);
    assert(type_of(kept) == float32);
}

returned :: () {
    assert(returns32() == 0.75);
}

arithmetic :: () {
    big: float64 = 2;
    m := 0.1;
    s := m * big;

    assert(type_of(m) == float64);
    assert(s == 0.2);

    single: float32 = 2;
    d := 0.5;

    assert(d < single);
    assert(type_of(d) == float32);

    e := 0.5;
    f := e * single;

    assert(type_of(e) == float32);
    assert(type_of(f) == float32);

    // A literal beside the local asks for nothing.
    plain := 0.5;
    plain = plain * 2.0 + 1.0;
    assert(type_of(plain) == float64);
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

    assert(type_of(short) == float64);
    assert(type_of(long) == float64);
}

nested :: () {
    n := 0.5;
    total: float32;

    for 0..2 {
        if it > 0 {
            while total < 1 {
                total += takes32(n);
            }
        }
    }

    assert(type_of(n) == float32);
    assert(total >= 1);
}

chained :: () {
    // Each local is resolved by its own uses.
    a := 0.5;
    b := 0.25;

    takes32(a);
    takes32(b);
    assert(type_of(a) == float32);
    assert(type_of(b) == float32);
}

address :: () {
    // The pointer is made from the type the uses resolve the local to.
    q := 0.5;
    p := *q;

    takes32(q);
    assert(type_of(q) == float32);
    assert(type_of(p) == *float32);
}

pointer_argument :: () {
    // The address of a local, given to a pointer parameter, asks for the type it points to.
    w := 0.5;

    edit32(*w);
    assert(type_of(w) == float32);
    assert(w == 1.5);

    t: *float32 = *w;

    assert(t.* == 1.5);
}

generic :: () {
    // A `$T` parameter takes the type the local has; it asks for none.
    g := 0.5;
    h := identity(g);

    assert(type_of(g) == float64);
    assert(type_of(h) == float64);

    k := 0.5;
    l := identity(k);

    takes32(k);
    assert(type_of(k) == float32);
    assert(type_of(l) == float32);
}

overloaded :: () {
    // With several overloads the call asks for nothing, so the local stays float64.
    one := 1.5;
    two := 1.5;

    assert(width(one) == 64);
    assert(type_of(one) == float64);

    takes64(two);
    assert(width(two) == 64);
}

main :: () {
    argument();
    assignment();
    declared();
    returned();
    arithmetic();
    precise();
    no_use();
    nested();
    chained();
    address();
    pointer_argument();
    generic();
    overloaded();
    print("ok\n");
}
