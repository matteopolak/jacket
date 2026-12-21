// Spec conformance: docs/spec/procedures/inlining.md
#import "Basic";

// Declaration: `inline` between `::` and the parameter list.
wrap_degrees :: inline (theta: float) -> float {
    result := theta;

    while result >= 360 result -= 360;
    while result < 0 result += 360;
    return result;
}

calls := 0;

counted :: (x: int) -> int {
    calls += 1;
    return x * 2;
}

sin_or_cos :: (x: int, use_cos: bool) -> int {
    if use_cos return x + 1000;
    return x;
}

// A call marked `inline` also works inside a larger expression, including a return statement.
pick :: (x: int, use_cos: bool) -> int {
    return inline sin_or_cos(x, use_cos);
}

// A constant bound to a procedure can be called inline.
alias :: counted;

// An inline procedure's pointer refers to a callable copy.
twice_inline :: inline (x: int) -> int {
    return x * 2;
}

// Recursion cannot be inlined away; the procedure still computes its result.
factorial :: inline (n: int) -> int {
    if n <= 1 return 1;
    return n * factorial(n - 1);
}

main :: () {
    // A call to an inline procedure behaves like any call.
    assert(wrap_degrees(370) == 10 && wrap_degrees(-30) == 330 && wrap_degrees(90) == 90);

    // Marking a call inline does not change what it computes, and works inside expressions.
    assert(inline counted(4) + inline counted(5) == 18);
    assert(calls == 2);
    assert(pick(5, false) == 5 && pick(5, true) == 1005);
    assert(inline alias(3) == 6);

    // An inline procedure taken as a value still can be called through the pointer.
    callable := twice_inline;

    assert(callable(21) == 42);

    // Arguments are evaluated once.
    calls = 0;
    assert(inline counted(counted(1)) == 4 && calls == 2);

    // Locals of the inlined body do not clash with the caller's.
    result := 99;

    assert(wrap_degrees(361) == 1 && result == 99);

    assert(factorial(5) == 120);
}
