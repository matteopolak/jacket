// Conformance for docs/language/type-inference.md.
#import "Basic";

two_values :: () -> int, string {
    return 2, "two";
}

three_values :: () -> s8, float64, bool {
    return 1, 2.5, true;
}

takes_u8 :: (v: u8) -> u8 {
    return v;
}

takes_f32 :: (v: float32) -> float32 {
    return v;
}

takes_f64 :: (v: float64) -> float64 {
    return v;
}

Vec :: struct {
    x: float;
    y: float;
}

main :: () {
    float_defaults();
    // Variables and constants.
    foo := 5;

    #assert type_of(foo) == s64;
    bar :: 5;

    #assert type_of(bar) == s64;
    flag := true;
    text := "text";
    ptr := *foo;

    #assert type_of(flag) == bool && type_of(text) == string && type_of(ptr) == *s64;
    assert(foo == bar, "a variable and a constant of the same value");

    // A declaration takes the type of its initializer, not of a later use.
    copy := foo;

    #assert type_of(copy) == s64;
    small: u8 = 7;
    from_small := small;

    #assert type_of(from_small) == u8;

    // Comma-separated declarations: each name takes the type of its own value.
    n, s := two_values();

    #assert type_of(n) == s64 && type_of(s) == string;
    a, b, c := three_values();

    #assert type_of(a) == s8 && type_of(b) == float64 && type_of(c) == bool;
    d, e := 1, "x";

    #assert type_of(d) == s64 && type_of(e) == string;

    // Integer values: untyped integers settle as the default integer type, a signed 64-bit one.
    k := 1 + 2 * 3;

    #assert type_of(k) == s64;
    shifted := 1 << 40;

    assert(shifted == 1099511627776, "a constant expression wider than 32 bits");
    #assert type_of(shifted) == s64;

    // The type of a numeric constant follows what a call argument expects.
    assert(takes_u8(200) == 200, "an integer constant becomes the parameter's type");
    assert(takes_f32(3) == 3.0 && takes_f64(3) == 3.0, "an integer constant for a float parameter");
    as_u8: u8 = 255;
    as_f: float64 = 2;

    assert(as_u8 == 255 && as_f == 2.0, "a typed declaration decides the type of its constant");

    // Expressions: downward inference reaches struct array literals.
    vectors: [2] Vec = .[.{ 1, 2 }, .{ 3, 4 }];

    assert(vectors[1].y == 4, "literals inside an array literal take the element type");
    deep := Vec.[.{ 5, 6 }];

    assert(deep[0].x == 5, "a typed array literal infers its elements");

    // Procedures: parameters and the return type are written, not inferred from the body.
    infer_param :: (x: $T) -> T {
        return x;
    }

    assert(infer_param(2) == 2 && infer_param("s") == "s", "polymorphic parameters take the argument's type");
    #assert type_of(infer_param(1.5)) == type_of(1.5);
    #assert type_of(infer_param(small)) == u8;

    print("ok\n");
}

// Untyped float constants default to float64, and a local takes the float type its first use asks for.
#if true {
    float_defaults :: () {
        duration := -1.0;

        #assert type_of(duration) == float64;
        plain := 0.1;

        #assert type_of(plain) == float64;
        assert(plain == 0.1, "a float64 default keeps the digits of the literal");
        precise := 7.89012345678901;

        #assert type_of(precise) == float64;

        // A local takes float32 from its first use.
        narrow := 0.5;

        assert(takes_f32(narrow) == 0.5);
        #assert type_of(narrow) == float32;

        // A use that asks for float64 keeps float64.
        wide := 0.1;

        assert(takes_f64(wide) == 0.1);
        #assert type_of(wide) == float64;

        // A constant keeps its own untyped float value.
        CONST :: 2.5;

        #assert type_of(CONST) == float64;
    }
}
