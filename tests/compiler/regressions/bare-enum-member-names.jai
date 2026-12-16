// A name that nothing declares is a member of the enum the context wants: `ARROW` for `.ARROW`.
// A name in scope keeps its meaning, and a name that is no member of the wanted enum stays an
// unknown identifier.
#import "Basic";

Cursor :: enum u8 {
    ARROW;
    IBEAM;
    WAIT;
}

Flags :: enum_flags u8 {
    READ;
    WRITE;
    EXEC;
}

Shape :: struct {
    cursor: Cursor;
    flags: Flags;
}

declared :: () -> Cursor {
    c: Cursor = ARROW;
    return c;
}

assigned :: () -> Cursor {
    c: Cursor;
    c = WAIT;
    return c;
}

take :: (c: Cursor) -> int {
    return cast(int) c;
}

defaulted :: (c: Cursor = IBEAM) -> int {
    return cast(int) c;
}

returned :: () -> Cursor {
    return WAIT;
}

returned_flags :: () -> Flags {
    return READ | EXEC;
}

mask :: (_c: Cursor, f: Flags = READ) -> int {
    return cast(int) f;
}

describe :: (c: Cursor, f: Flags) -> int {
    return cast(int) c * 10 + cast(int) f;
}

// An overload by enum type: the bare name counts like `.WAIT` does.
pick :: (c: Cursor) -> int {
    return ifx c == .IBEAM then 1 else 0;
}

pick :: (s: Shape) -> int {
    return 2;
}

pick :: (n: string) -> int {
    return 3;
}

switched :: (c: Cursor) -> int {
    if c == {
        case ARROW; return 10;
        case IBEAM; return 20;
        case; return 30;
    }
}

shadowed :: () -> bool {
    ARROW := Cursor.IBEAM;
    c: Cursor = ARROW;
    return c == .IBEAM;
}

main :: () {
    assert(declared() == .ARROW);
    assert(assigned() == .WAIT);
    assert(take(IBEAM) == 1);
    assert(defaulted() == 1);
    assert(returned() == .WAIT);
    assert(returned_flags() == (Flags.READ | .EXEC));

    shape := Shape.{ cursor = WAIT, flags = WRITE | EXEC };

    assert(shape.cursor == .WAIT);
    assert(shape.flags == (Flags.WRITE | .EXEC));

    list := Cursor.[ARROW, IBEAM, WAIT];

    assert(list[2] == .WAIT);

    x := Cursor.IBEAM;

    assert(x == IBEAM);
    assert(IBEAM == x);
    assert(x != ARROW);

    f := Flags.READ | WRITE;

    assert((f & WRITE) == WRITE);
    assert((f & EXEC) != EXEC);
    assert(f == (Flags.READ | .WRITE));

    assert(describe(WAIT, READ) == 21);
    assert(mask(ARROW) == 1);
    assert(mask(ARROW, WRITE | EXEC) == 6);
    assert(mask(ARROW, (READ | WRITE | EXEC) & ~WRITE) == 5);

    all: Flags = READ | WRITE | EXEC;
    rest: Flags = all & ~WRITE;

    assert(rest == (Flags.READ | .EXEC));
    assert(switched(ARROW) == 10);
    assert(switched(WAIT) == 30);
    assert(shadowed());

    assert(pick(IBEAM) == 1);
    assert(pick("name") == 3);
    assert(pick(.{ cursor = WAIT }) == 2);

    print("ok\n");
}

//= stdout
//| ok
