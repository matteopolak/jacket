// Spec conformance: docs/spec/procedures/lambdas.md
#import "Basic";

n: int;
total: int;

twice :: (body: () -> (), times: int) {
    for 1..times body();
}

apply_pair :: (a: int, b: int, f: (int, int) -> int) -> int {
    return f(a, b);
}

// A block body's result type is the type of what it returns.
successor :: (x) => {
    next := x + 1;
    return next;
};

result_of :: (x: int, p: (int) -> $R) -> R {
    return p(x);
}

// A quick lambda bound with `::` is polymorphic; each use gets its own instance.
scale :: (x) => x * 3;

LIMIT :: 5;

main :: () {
    assert(successor(1) == 2 && type_of(successor(cast(u8) 1)) == u8, "block lambda result");
    assert(result_of(1, (x) => {
        return 2.5;
    }) == 2.5, "a block lambda binds the result type");

    // Anonymous procedures: a block-bodied literal passed as an argument runs its body on every call.
    twice(() {
        n += 1;
    }, 3);
    assert(n == 3);

    // A declaration binds a name to a lambda; the name is separate from the anonymous procedure.
    square := (x: int) -> int {
        return x * x;
    };

    assert(square(7) == 49);
    assert(apply_pair(4, 5, (a, b) => a - b) == -1);

    twice(() => {
        total += 10;
    }, 2);
    assert(total == 20);

    // Parameter types come from the expected procedure type.
    halve: (float64) -> float64 = x => x / 2;

    assert(halve(5) == 2.5);

    // Nested procedures: visible only inside the enclosing procedure, and they may use its
    // constants but not its locals.
    helper :: (x: int) -> int {
        return x + LIMIT;
    }

    outer_constant :: 100;

    uses_constant :: (x: int) -> int {
        return x + outer_constant;
    }

    assert(helper(1) == 6 && uses_constant(1) == 101);

    // Quick lambdas: a shorthand for a polymorphic lambda, compiled again for each argument type.
    assert(scale(4) == 12);
    assert(scale(0.5) == 1.5);
    assert(type_of(scale(cast(u8) 2)) == u8);

    // A quick lambda can contain more than one return statement.
    clamp: (int) -> int = x => {
        if x < 0 return 0;
        if x > 10 return 10;
        return x;
    };

    assert(clamp(-4) == 0 && clamp(4) == 4 && clamp(40) == 10);

    // Lambdas take values through their parameters, not through captures: a global is visible.
    n = 0;

    bump := () {
        n += 1;
    };

    bump();
    bump();
    assert(n == 2);
}
