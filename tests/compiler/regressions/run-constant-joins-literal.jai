// Ours: an integer `#run` computed has a type of its own, a literal does not, and the two
// join to the same type in either order.
#import "Basic";

RU32 :: #run -> u32 {
    return 1;
}

SMALL :: #run -> u8 {
    return 1;
}

BIG :: #run -> s64 {
    return 5;
}

ALIAS :: RU32;
SUM :: RU32 + 1;
CONST: s64 : 5;
LIT :: 5;

pick :: (a: $T, b: T) -> T {
    return b;
}

// A parameter written with a type has that type, and one that took a computed constant keeps it.
Sized :: struct($N: u32) {
    check :: () {
        expect(type_of(0 + N), u32);
        expect(type_of(N + 0), u32);
    }
}

baked :: ($n: u32) {
    expect(type_of(0 + n), u32);
}

whole :: (n: u32) {
    expect(type_of(0 + n), u32);
}

WHOLE :: #bake_arguments whole(n = RU32);

expanded :: (v: $T) #expand {
    expect(type_of(0 + v), u32);
}

expanded_baked :: ($v: u32) #expand {
    expect(type_of(0 + v), u32);
}

// An import's argument keeps the type too, and is told from a literal of the same value.
Counted :: #import,string "#module_parameters(COUNT := 3); kind :: () -> Type { return type_of(0 + COUNT); }"(COUNT = RU32);
Plain :: #import,string "#module_parameters(COUNT := 3); kind :: () -> Type { return type_of(0 + COUNT); }"(COUNT = 1);

R200 :: #run -> u8 {
    return 200;
}

expect :: (got: Type, want: Type, at := #caller_location) {
    if got != want {
        print("line %: % is not %\n", at.line_number, got, want);
        exit(1);
    }
}

main :: () {
    expect(type_of(0 + RU32), u32);
    expect(type_of(RU32 + 0), u32);
    expect(type_of(LIT + ALIAS), u32);
    expect(type_of(ALIAS + LIT), u32);
    expect(type_of(0 + SUM), u32);
    expect(type_of(BIG + RU32), s64);
    expect(type_of(RU32 + BIG), s64);
    expect(type_of(-1 + RU32), s64);
    expect(type_of(RU32 + -1), s64);

    expect(type_of(.[0, RU32]), type_of(.[RU32, 0]));
    expect(type_of(.[0, RU32][0]), u32);
    expect(type_of(.[BIG, SMALL][0]), s64);
    expect(type_of(.[SMALL, BIG][0]), s64);
    expect(type_of(.[0, LIT, ALIAS][0]), u32);

    expect(type_of(pick(0, RU32)), u32);
    expect(type_of(pick(RU32, 0)), u32);
    expect(type_of(min(0, RU32)), u32);
    expect(type_of(min(RU32, 0)), u32);

    // Literals alone are what they were.
    expect(type_of(0 + LIT), s64);
    expect(type_of(.[0, LIT][0]), s64);

    // The result still takes the type it meets.
    Sized(RU32).check();
    Sized(5).check();
    baked(RU32);
    WHOLE();
    expanded(RU32);
    expanded_baked(RU32);

    // A result the computed type does not hold is an `s64`.
    expect(type_of(100 + R200), s64);
    expect(type_of(R200 + 100), s64);
    assert(100 + R200 == 300 && R200 + 100 == 300);

    expect(Counted.kind(), u32);
    expect(Plain.kind(), s64);

    small: u8 = 0 + RU32;
    wide: u64 = BIG + SMALL;

    print("% %\n", small, wide);
}
//= stdout 1 6
