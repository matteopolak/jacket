// Conformance checks for docs/spec/procedures/procedure-calls.md.
#import "Basic";

// Call syntax: a declaration `name :: ()` is distinct from the call `name()`.
my_func :: () -> int {
    return 42;
}

// Call-like expressions: a name followed by parenthesized arguments is a call, a macro invocation
// or a struct instantiation, settled by what the name refers to.
Pair :: struct(A: Type, B: Type) {
    first: A;
    second: B;
}

is_macro :: (x: int) -> int #expand {
    return x + 1;
}

is_proc :: (x: int) -> int {
    return x + 2;
}

// Resolution: overloads, operators and polymorphic procedures take part; the target of a simple
// arithmetic operation is fixed at compile time.
combine :: (a: int, b: int) -> int {
    return a + b;
}

combine :: (a: string, b: string) -> string {
    return tprint("%%", a, b);
}

combine :: (a: $T) -> T {
    return a;
}

V :: struct {
    x: int;
}

operator + :: (a: V, b: V) -> V {
    return .{ a.x + b.x };
}

// Evaluation: a procedure's effect happens only when it is called, and the first return value is
// the value of a call used in an expression.
effects := 0;

noisy :: () -> int, string {
    effects += 1;
    return 7, "seven";
}

unused :: () {
    effects += 1000;
}

// Argument passing: a pointer to a struct goes to a parameter that takes the struct.
Format :: struct {
    width: int;
}

width_of :: (f: Format) -> int {
    return f.width;
}

// Compile-time calls: `#run` evaluates the call at compile time and yields its value.
square :: (a: int) -> int {
    return a * a;
}

SQUARED :: #run square(12);

// `#procedure_of_call` resolves a call to a procedure without running it.
resolved :: #procedure_of_call combine("a", "b");

main :: () {
    // Call syntax.
    assert(my_func() == 42, "a call is the name and parentheses");

    // Call-like expressions.
    p := Pair(int, string).{ 1, "x" };

    #assert type_of(p) == Pair(int, string);
    assert(is_macro(1) == 2 && is_proc(1) == 3, "a macro and a procedure are called alike");

    // Resolution.
    assert(combine(1, 2) == 3 && combine("a", "b") == "ab" && combine(2.5) == 2.5, "overloads, plain and polymorphic");
    assert((V.{ 1 } + V.{ 2 }).x == 3, "an operator overload resolves like a call");

    // Evaluation.
    assert(effects == 0, "nothing happens until a procedure is called");
    n := noisy();

    assert(n == 7 && effects == 1, "the value of a call is its first return value");
    q, r := noisy();

    assert(q == 7 && r == "seven" && effects == 2, "a declaration may take every return value");
    n = noisy();
    assert(n == 7, "an assignment takes a call on the right");

    // Argument passing.
    f := Format.{ 5 };
    pf := *f;

    assert(width_of(pf) == 5, "a pointer to a struct is dereferenced for a struct parameter");

    // Compile-time calls.
    assert(SQUARED == 144, "#run yields the returned value");

    // procedure_of.
    assert(resolved("c", "d") == "cd", "the call resolves to the overload it would run");

    print("ok\n");
}
