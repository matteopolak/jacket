// Ours: a single-file program with every kind of top-level declaration, for the declaration
// edits of the incremental-equals-fresh checker.
#import "Basic";

LIMIT :: 8;
counter: int;
names: [3] string = .["a", "b", "c"];

Color :: enum {
    RED;
    GREEN;
    BLUE;
}

Vec :: struct {
    x: float;
    y: float;
}

Wrapper :: struct {
    inner: Vec;
    color: Color;
    id: int;
}

operator + :: (a: Vec, b: Vec) -> Vec {
    return .{ a.x + b.x, a.y + b.y };
}

length_squared :: (v: Vec) -> float {
    return v.x * v.x + v.y * v.y;
}

make_wrapper :: (id: int) -> Wrapper {
    w: Wrapper;
    w.id = id;
    w.color = .GREEN;
    w.inner = .{ 1, 2 };

    return w;
}

bump :: () -> int {
    counter += 1;
    return counter;
}

clamp_limit :: (n: int) -> int {
    if n > LIMIT return LIMIT;
    return n;
}

twice :: (n: int) -> int {
    return n * 2;
}

describe_color :: (c: Color) -> string {
    if c == {
        case .RED; return "red";
        case .GREEN; return "green";
        case .BLUE; return "blue";
    }

    return "";
}

swap_values :: (a: *$T, b: *T) {
    t := a.*;
    a.* = b.*;
    b.* = t;
}

total_length :: (items: [] Vec) -> float {
    total := 0.0;
    for items total += length_squared(it);
    return total;
}

main :: () {
    v := Vec.{ 3, 4 } + Vec.{ 1, 1 };
    w := make_wrapper(clamp_limit(twice(bump())));
    x, y := 1, 2;

    swap_values(*x, *y);
    print("% % % %\n", length_squared(v), w.id, describe_color(w.color), names[0]);
    print("%\n", total_length(.[v, w.inner]));
}
