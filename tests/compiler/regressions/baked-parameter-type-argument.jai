// Ours: a constant parameter takes the types an ordinary one does: `u64` is a type and no number, so only
// `($T: Type)` matches `zero(u64)`.
#import "Basic";

Pick :: enum {
    TYPE;
    NUMBER;
    TEXT;
    PROCEDURE;
}

zero :: ($T: Type) -> T {
    value: T;
    return value;
}

zero :: ($$value: u64) -> u64 {
    return value;
}

pick :: ($T: Type) -> Pick {
    return .TYPE;
}

pick :: ($n: s64) -> Pick {
    return .NUMBER;
}

pick :: ($s: string) -> Pick {
    return .TEXT;
}

pick :: ($f: () -> int) -> Pick {
    return .PROCEDURE;
}

seven :: () -> int {
    return 7;
}

main :: () {
    v := zero(u64);

    assert(v == 0 && type_of(v) == u64);
    assert(zero(5) == 5);
    assert(!zero(bool));

    assert(pick(string) == .TYPE);
    assert(pick(3) == .NUMBER);
    assert(pick("three") == .TEXT);
    assert(pick(seven) == .PROCEDURE);
    print("ok\n");
}
