// Conformance checks for docs/spec/procedures/procedure-declarations.md.
#import "Basic";

// Declaration syntax: name, `::`, a parameter list, an optional `->` result type and a body.
add :: (a: int, b: int) -> int {
    return a + b;
}

// A procedure with no parameters has an empty list.
ping :: () -> string {
    return "ping";
}

// A procedure value is declared with a single colon and holds a procedure of its type.
handler: (value: *int) -> void;

store_one :: (value: *int) {
    value.* = 1;
}

// A signature without a body names a procedure type only with `#type`.
Predicate :: #type (r: int) -> bool;

is_positive :: (r: int) -> bool {
    return r > 0;
}

// Parameters and return values: named returns, defaults, a trailing comma in the list.
halve :: (n: int) -> (half: int, rest: int) {
    half = n / 2;
    rest = n - half;

    return half, rest;
}

single_named :: (n: int) -> (doubled: int) {
    doubled = n * 2;

    return doubled;
}

with_default :: (
    a: int,
    handle: *void = null,
    scale := 3,
) -> int {
    if handle return a;

    return a * scale;
}

// Constant procedures: `::` infers the type from the value and is the same as the long form.
inferred :: (x: int) -> int {
    return x + 1;
}

explicit: ((x: int) -> int) : (x: int) -> int {
    return x + 1;
}

// A call that names a constant is rewritten to name the procedure it refers to.
alias :: inferred;

// Names and notes: a lambda is anonymous until a name is bound; a note sits on the declaration.
tagged :: (x: int) -> int {
    return x;
} @tagged

// Procedure headers and bodies: headers come first, so mutually recursive procedures compile.
is_even :: (n: int) -> bool {
    if n == 0 return true;

    return is_odd(n - 1);
}

is_odd :: (n: int) -> bool {
    if n == 0 return false;

    return is_even(n - 1);
}

// A body dereferences pointers automatically.
Point :: struct {
    x, y: int;
}

sum_fields :: (p: *Point) -> int {
    return p.x + p.y;
}

// A body may call a constant declared later in the same file.
later_user :: () -> int {
    return later_constant_proc();
}

later_constant_proc :: () -> int {
    return 8;
}

// Header restrictions: `#this` may name the enclosing struct in a member procedure's header.
Counter :: struct {
    n: int;

    bump :: (c: *#this, by: int) -> int {
        c.n += by;

        return c.n;
    }
}

main :: () {
    // Declaration syntax.
    assert(add(1, 2) == 3 && ping() == "ping", "the forms with and without parameters");
    n := 0;

    handler = store_one;
    handler(*n);
    assert(n == 1, "a procedure value holds a procedure");

    // A signature without a body.
    pred: Predicate = is_positive;

    assert(pred(1) && !pred(-1), "#type names a procedure type");

    // Parameters and return values.
    h, r := halve(7);

    assert(h == 3 && r == 4, "named return values");
    assert(single_named(4) == 8, "one named return value");
    assert(with_default(2) == 6 && with_default(2, null, 5) == 10 && with_default(2, *n) == 2, "defaults and the trailing comma");

    // Constant procedures.
    assert(inferred(1) == 2 && explicit(1) == 2 && alias(1) == 2, "the short form is the long form");
    #assert type_of(inferred) == type_of(explicit);
    assert(tagged(3) == 3, "a note on the declaration leaves the procedure unchanged");

    // Names: a procedure bound to a name, and one that is not.
    anonymous := (x: int) -> int {
        return x * 10;
    };

    assert(anonymous(2) == 20, "an anonymous procedure called through a variable");

    // Headers and bodies.
    assert(is_even(10) && is_odd(7) && !is_even(3), "mutual recursion");
    assert(sum_fields(*(Point.{ 3, 4 })) == 7, "automatic dereference in a body");
    assert(later_user() == 8, "a later constant is reachable");

    ctr: Counter;

    assert(Counter.bump(*ctr, 2) == 2 && ctr.n == 2, "#this in a member procedure's header");

    print("ok\n");
}
