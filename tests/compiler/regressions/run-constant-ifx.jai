// Ours: an `ifx` of an integer `#run` computed and a literal keeps the computed type, and two
// types of their own meet in the wider one.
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

CONST: s64 : 5;
LIT :: 5;

expect :: (got: Type, want: Type, at := #caller_location) {
    if got != want {
        print("line %: % is not %\n", at.line_number, got, want);
        exit(1);
    }
}

main :: () {
    x := true;

    expect(type_of(ifx x then 0 else RU32), u32);
    expect(type_of(ifx x then RU32 else 0), u32);
    expect(type_of(ifx x then LIT else RU32), u32);
    expect(type_of(ifx x then -1 else RU32), s64);
    expect(type_of(ifx x then SMALL else BIG), s64);
    expect(type_of(ifx x then BIG else SMALL), s64);
    expect(type_of(ifx x then SMALL else CONST), s64);
    expect(type_of(ifx x then CONST else SMALL), s64);
    expect(type_of(ifx true then SMALL else BIG), s64);
    expect(type_of(ifx true then 0 else RU32), u32);

    // Literals alone are what they were.
    expect(type_of(ifx x then 0 else LIT), s64);

    // The result still takes the type it meets.
    small: u8 = ifx x then 0 else RU32;
    wide: u64 = ifx x then BIG else SMALL;

    print("% %\n", small, wide);
}
//= stdout 0 5
