// Checks the rules of docs/spec/basics/constants.md.
#import "Basic";

// Declaration syntax: `::` declares a constant, and it stays constant when its value uses other constants.
NUM_COLUMNS :: 4;
NUM_CELLS :: NUM_COLUMNS * 2;
ASPECT :: (224.0 / 288.0);
MARGIN_X: s32 : 7;

Offset :: struct {
    x, y, z: float;
}

HEIGHT_OFFSET :: Offset.{ z = 1.5 };

// Kinds and types: a constant can name a value, an enum, a struct or a procedure.
Mode :: enum {
    SLOW;
    FAST;
}

TIMES_TWO :: (n: int) -> int {
    return n * 2;
}

FAVOURITE :: Mode.FAST;
SIZES :: int.[2, 4, 8];
GREETING :: "hello";

// Folding: arithmetic, strings and arrays on constants are folded at compile time.
FOLDED :: NUM_COLUMNS * 100 + 3;
#assert FOLDED == 403;
#assert GREETING.count == 5;
#assert SIZES.count == 3 && SIZES[1] == 4;

// Placement: a constant declared below its use is visible throughout the file.
EARLIER :: LATER_VALUE + 1;
LATER_VALUE :: 41;

// Compile-time parameters: a procedure can require a constant and use it in a constant expression.
fixed_array_size :: ($N: int) -> int {
    storage: [N] u8;
    return storage.count;
}

takes_u8 :: (v: u8) -> u8 {
    return v;
}

takes_float :: (v: float) -> float {
    return v;
}

// Scope: constants and globals are in scope across the file without being passed in.
reads_constant :: () -> int {
    return NUM_COLUMNS + cast(int) MARGIN_X;
}

Extent :: struct {
    x := 4;
    y := 5;
}

EXTENT :: Extent.{ 6, 7 };

main :: () {
    // A member read from a constant struct literal is constant.
    extent_cells: [EXTENT.x * EXTENT.y] u8;

    #assert extent_cells.count == 42;

    assert(NUM_COLUMNS == 4 && NUM_CELLS == 8 && MARGIN_X == 7);
    assert(ASPECT > 0.77 && ASPECT < 0.78);
    assert(type_of(MARGIN_X) == s32);
    assert(HEIGHT_OFFSET.z == 1.5 && HEIGHT_OFFSET.x == 0);

    // The declaration of a type is a constant whose own type is `type`.
    assert(type_of(Offset) == Type && type_of(Mode) == Type);
    assert(TIMES_TWO(21) == 42 && FAVOURITE == .FAST && SIZES[2] == 8 && GREETING == "hello");

    // Every use of a constant is replaced by its value: it can size an array and be a case value.
    cells: [NUM_CELLS] int;

    assert(cells.count == 8);
    kind := 4;
    hit := false;

    if kind == {
        case NUM_COLUMNS; hit = true;
    }

    assert(hit);

    // A numeric constant takes the type that a call or declaration asks for.
    assert(takes_u8(NUM_COLUMNS) == 4 && takes_float(NUM_COLUMNS) == 4);
    narrow: s16 = NUM_COLUMNS;

    assert(narrow == 4);

    // Placement: inside a procedure a constant can be used before the line that declares it.
    assert(EARLIER == 42);

    assert(BELOW * 2 == 6);
    BELOW :: 3;

    // Compile-time parameter in a later constant expression.
    COUNT :: fixed_array_size(5);

    assert(COUNT == 5);

    // Scope: procedures read constants directly.
    assert(reads_constant() == 11);

    // `is_constant` is true for a compile-time constant and false for a runtime value.
    runtime := 4;
    fixed := int.[1, 2, 3];

    assert(is_constant(NUM_COLUMNS) && is_constant(fixed.count) && !is_constant(runtime));
    assert(is_constant(NUM_COLUMNS + 1) && !is_constant(runtime + 1));

    // not yet: `is_constant(cast(bool) fixed)` is true for a fixed array, whose count is known, and false for a
    // runtime array. jaic gives false for both.
}
