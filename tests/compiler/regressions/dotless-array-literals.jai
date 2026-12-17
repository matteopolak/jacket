// `[ ... ]` in expression position is an array literal that takes its type from the target, like `.[ ... ]`.
// A bracket group is an array type when an element type follows it (`[4] int`, `[] u8`, `[..] u8`) and a literal
// otherwise (`;`, `,`, `)`, `}`, an operator, `then`, `else`). `.[` and `.{` stay valid.
#import "Basic";

Vector3 :: struct {
    x, y, z: float;
}

pair :: () -> [] s64, [] s64 {
    return [], [];
}

SQUARES: [4] s64 : [0, 1, 4, 9];

sum :: (values: [] s64) -> s64 {
    total: s64;
    for values total += it;
    return total;
}

main :: () {
    a, b := pair();

    print("pair %, %\n", a.count, b.count);
    assert(a.count == 0 && b.count == 0);

    table: [3] s64 = [10, 20, 30];

    print("table % % %\n", table[0], table[1], table[2]);
    assert(table[0] == 10 && table[2] == 30);

    print("squares %\n", SQUARES[3]);
    assert(SQUARES[3] == 9);

    position: Vector3 = { 0.0, 0.5, 3.0 };

    print("position %\n", position.y);
    assert(position.y == 0.5);

    total := sum([1, 2, 3]);

    print("sum %\n", total);
    assert(total == 6);

    nested: [2][2] s64 = [[1, 2], [3, 4]];

    print("nested %\n", nested[1][0]);
    assert(nested[1][0] == 3);

    picked := ifx total > 5 then [7, 8] else [9, 10];

    print("picked %\n", picked[0]);
    assert(picked[0] == 7);

    dotted: [2] s64 = .[5, 6];

    assert(dotted[1] == 6);

    // `[N] T` is still a type.
    size := size_of([4] s64);

    print("size %\n", size);
    assert(size == 32);
}
// Cites: [@corpus-commits-2026-12-01-array-syntax-yanchith-editor], [@jblow-stream-value, 2:37:57]
