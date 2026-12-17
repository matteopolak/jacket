#import "Basic";

// Passing a polymorphic lambda or an overload set to a polymorphic procedure-typed parameter.
map :: (array: [] $T, f: (T) -> $R) -> [..] R {
    result: [..] R;
    for array array_add(*result, f(it));
    return result;
}

square :: x => x * x;

twice :: (x: int) -> int {
    return x * 2;
}

twice :: (s: string) -> string {
    return tprint("%%", s, s);
} @TempAllocates

// `s` is only there to be named at the call.
varargs_named :: (s: string, i: int, v: ..Any) -> int {
    return i * 100 + v.count;
} @jailint_allow(unused_parameter)

main :: () {
    ints := int.[1, 2, 3];
    sq := map(ints, square);

    assert(sq.count == 3 && sq[2] == 9, "square");

    doubled := map(ints, twice);

    assert(doubled[1] == 4, "overload on int");

    strs := string.["a", "b"];
    ss := map(strs, twice);

    assert(ss[1] == "bb", "overload on string");

    // A named variadic keeps absorbing positional values until a later named argument.
    assert(varargs_named(s = "x", v = 1, "are", 2.0, i = 3) == 303);
}
// Cites: [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:46:25], [@jblow-stream-2019-01-29-big-structural-change-again-compiler-uh, 0:33:00]
