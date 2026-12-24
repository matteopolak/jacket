// A `return` with values gives the values it names, even when a named struct result is built in the
// caller's memory: a `defer` that changes the result afterwards does not change them, and returning
// two named results in the other order swaps them. The same holds for a result of any other type.
// Ours: a `return` evaluates its values before it writes any result or runs a `defer`.
S :: struct {
    a, b, c: int;
}

other :: () -> (x: S) {
    x.a = 1;
    y: S;
    y.a = 7;
    defer x.a = 5;

    return y;
}

itself :: () -> (x: S) {
    x.a = 1;
    defer x.a = 5;
    return x;
}

literal :: () -> (x: S, n: int) {
    x.a = 1;
    defer x.a = 5;
    return .{ 2, 3, 4 }, 1;
}

swapped :: () -> (p: S, q: S) {
    p.a = 1;
    q.a = 2;
    return q, p;
}

swapped_arrays :: () -> (p: [3] int, q: [3] int) {
    p[0] = 1;
    q[0] = 2;
    return q, p;
}

member :: () -> (first: [3] int, whole: S) {
    whole = .{ 4, 5, 6 };
    first[0] = 9;
    return .[whole.b, first[0], 0], .{ first[0], 0, 0 };
}

main :: () {
    assert(other().a == 7);
    assert(itself().a == 1);

    x, n := literal();

    assert(x.a == 2 && x.b == 3 && n == 1);

    p, q := swapped();

    assert(p.a == 2 && q.a == 1);

    r, s := swapped_arrays();

    assert(r[0] == 2 && s[0] == 1);

    first, whole := member();

    assert(first[0] == 5 && first[1] == 9 && whole.a == 9);
}

#import "Basic";
