// Conformance checks for docs/language/polymorphic-parameters.md.
#import "Basic";

// Compile-time parameters: `$` before a name bakes the argument; inside, its value is a constant.
repeat_count :: ($N: int) -> int {
    #assert N > 0;
    total := 0;
    for 1..N total += 1;
    return total;
}

// A baked `bool` selects code with `#if`, and the choice is made at compile time in every case.
trig :: ($IS_SIN: bool, angle: float) -> float {
    #if IS_SIN return angle * 2;
    else return angle * 3;
}

// A type parameter must be resolved before a value of that type can be created.
zero_of :: ($T: Type) -> T {
    value: T;
    return value;
}

// Polymorphic type parameters: `X: $T` declares T, which is also an ordinary constant in the body.
size_and_name :: (x: $T) -> int, string {
    return size_of(T), tprint("%", T);
}

pick_first :: (items: [] $T) -> T {
    return items[0];
}

// A `$T` may sit inside a parameterized type.
Box :: struct(T: Type) {
    value: T;
}

unbox :: (b: Box($T)) -> T {
    return b.value;
}

// Slash notation accepts a struct that contains the named struct as an `#as` base.
Table :: struct(K: Type, V: Type) {
    keys: [4] K;
    Value_Type :: V;
}

Fancy :: struct {
    #as using base: Table(int, float);
    note: string;
}

value_size :: (t: $T/Table) -> int {
    return size_of(T.Value_Type);
}

// Instantiation: each distinct value of a baked parameter gives its own instance, and a baked
// parameter is no runtime parameter.
runtime_args :: ($N: int, x: int) -> int {
    return N * x;
}

// A `$f` parameter names the procedure: a baked version is made for each argument.
call_twice :: ($f: (int) -> int, x: int) -> int {
    return f(f(x));
}

inc :: (x: int) -> int {
    return x + 1;
}

dbl :: (x: int) -> int {
    return x * 2;
}

// Return types: a type variable that only the result mentions needs an explicit type argument.
make :: ($T: Type) -> T {
    value: T;
    return value;
}

main :: () {
    // Compile-time parameters.
    assert(repeat_count(4) == 4, "baked N is a constant");
    assert(trig(true, 1.0) == 2.0 && trig(false, 1.0) == 3.0, "static if on a baked bool");
    assert(zero_of(int) == 0 && zero_of(string) == "", "a type argument creates a value of the type");

    // Polymorphic type parameters.
    n, name := size_and_name(cast(s16) 1);

    assert(n == 2 && name == "s16", "T is a constant in the body");
    assert(pick_first(int.[7, 8]) == 7 && pick_first(string.["a"]) == "a", "[] $T");
    assert(unbox(Box(int).{ 5 }) == 5 && unbox(Box(string).{ "x" }) == "x", "$T inside a parameterized type");
    fancy: Fancy;

    assert(value_size(fancy) == 4 && value_size(Table(int, float64).{}) == 8, "$T/Table accepts an #as base");

    // Instantiation.
    assert(runtime_args(3, 4) == 12, "a baked parameter takes no runtime argument");
    assert(call_twice(inc, 1) == 3 && call_twice(dbl, 3) == 12, "a $f parameter bakes the procedure");

    // Return types.
    m := make(float);

    #assert type_of(m) == float;
    assert(make(int) == 0, "the type is named by the caller");

    print("ok\n");
}
