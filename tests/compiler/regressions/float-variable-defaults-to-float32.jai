// A variable, global, member or parameter whose type comes from an untyped float constant is a
// float32. A constant declaration stays untyped, so it keeps float64 precision.
#import "Basic";
#import "Math";
#import "POSIX";

TENTH :: 0.1;
SUM :: 2 * 1.5;
WIDTH :: 0.1;

global_scale := 1.0;

Style :: struct {
    opacity := 1.0;
}

takes32 :: (v: float32) -> float32 {
    return v;
}

takes64 :: (v: float64) -> float64 {
    return v;
}

fade :: (alpha: float32, opacity := 1.0) -> float32 {
    assert(type_of(opacity) == float32);
    return alpha * opacity;
}

main :: () {
    // Locals, whatever uses they have.
    x := 1.0;
    folded := 2 * 1.5;
    precise := 0.1;

    assert(type_of(x) == float32);
    assert(type_of(folded) == float32);
    assert(type_of(precise) == float32);
    assert(takes64(x) == 1.0);
    assert(takes32(folded) == 3.0);

    // A choice between untyped float constants is one too, and binds `$T` as a float32 does.
    pick := cast(bool) takes32(1);
    target := ifx pick then 0.9 else WIDTH;
    whole := ifx pick then 1 else 2;

    assert(type_of(target) == float32);
    assert(type_of(whole) == s64);
    assert(type_of(max(x, target)) == float32);

    // An integer meeting an untyped float constant is converted to the float32 that a variable
    // declared from the result has.
    percent := 50;
    fraction := percent / 100.0;
    wide: float64 = 2;
    mixed := wide * 0.5;

    assert(type_of(fraction) == float32);
    assert(fraction == 0.5);
    assert(type_of(mixed) == float64);
    assert(type_of(percent / 100.0) == float32);

    // Globals, members and parameter defaults.
    assert(type_of(global_scale) == float32);

    style: Style;

    assert(type_of(style.opacity) == float32);
    assert(fade(0.5) == 0.5);
    assert(fade(0.5, 0.5) == 0.25);

    // Constants stay untyped and exact.
    assert(type_of(TENTH) == float64);
    assert(cast(float64) TENTH == 0.1);
    assert(type_of(SUM) == float64);

    // A float32 variable multiplied into a float32 member.
    color: Vector4;
    color.w = 1.0;
    color.w *= x;
    assert(color.w == 1.0);

    // With Math and POSIX both imported, a float32 variable picks Math's float32 floor.
    v := 1.0;
    r := floor(12 * v);

    assert(type_of(r) == float32);
    assert(r == 12.0);

    // The type of an untyped float constant itself is float64. A `$T` that only untyped constants
    // bind is a float32.
    assert(type_of(1.5) == float64);
    assert(type_of(max(0.0, 1.0)) == float32);

    print("ok\n");
}
