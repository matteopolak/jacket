// Conformance checks for docs/spec/polymorphism/polymorphic-functions.md.
#import "Basic";

// Generic parameters: `$T` stands for the type of parameters and of the result, and an `#assert`
// narrows T to a chosen set.
clamp_to :: (value: $T, low: T, high: T) -> T {
    if value < low return low;
    if value > high return high;
    return value;
}

numeric_only :: (v: $T) -> T {
    #assert T == int || T == float || T == s32;
    return v;
}

// Argument types: one procedure takes unsigned or signed arguments; a recursive one covers integers
// and floats.
double_it :: (a: $T) -> T {
    return a + a;
}

power :: (base: $T, exponent: int) -> T {
    if exponent == 0 return 1;
    return base * power(base, exponent - 1);
}

// Instantiation: the body is specialized per type, so code that depends on T differs per instance.
describe :: (v: $T) -> string {
    #if T == string return "string";
    else #if (cast(*Type_Info) T).type == .POINTER return "pointer";
    else #if (cast(*Type_Info) T).type == .STRUCT return "struct";
    else #if (cast(*Type_Info) T).type == .INTEGER return "integer";
    else return "other";
}

Point :: struct {
    x, y: int;
}

count_instance :: (v: $T) -> int {
    #if T == int {
        return 1;
    } else {
        return 2;
    }
}

// Passing polymorphic procedures: the call settles the type parameter.
apply :: (f: (s64) -> s64, v: s64) -> s64 {
    return f(v);
}

apply_poly :: (v: $T, f: (T) -> T) -> T {
    return f(v);
}

negate :: (a: $T) -> T {
    return -a;
}

// Interchange: constants folded into a more general signature give a compile-time form of currying.
scale :: (factor: int, value: int) -> int {
    return factor * value;
}

triple :: #bake_arguments scale(factor = 3);

main :: () {
    // Generic parameters.
    assert(clamp_to(5, 1, 3) == 3 && clamp_to(0.5, 1.0, 2.0) == 1.0, "$T for parameters and result");
    #assert type_of(clamp_to(5, 1, 3)) == int;
    #assert type_of(clamp_to(cast(u8) 1, 2, 3)) == u8;
    assert(numeric_only(2) == 2 && numeric_only(2.5) == 2.5, "an #assert narrows T");

    // Argument types.
    a: u64 = 5;
    b: s64 = -5;

    assert(double_it(a) == 10 && double_it(b) == -10, "unsigned and signed arguments");
    assert(power(2, 10) == 1024 && power(1.5, 2) == 2.25, "a recursive polymorphic procedure");

    // Instantiation.
    ptr := *b;
    pt := Point.{ 1, 2 };

    assert(describe("s") == "string" && describe(ptr) == "pointer" && describe(pt) == "struct" && describe(1) == "integer", "instances for each kind of argument");
    assert(count_instance(1) == 1 && count_instance("s") == 2, "each instance is its own copy");
    fa: (int) -> int = negate;
    fb: (int) -> int = negate;

    assert(fa == fb, "calls with identical type arguments share one instance");
    fc: (float) -> float = negate;

    assert(cast(*void) fa != cast(*void) fc, "other type arguments get another instance");

    // Passing polymorphic procedures.
    assert(apply(negate, 4) == -4, "a polymorphic procedure passed to a plain one is specialized there");
    assert(apply_poly(4, negate) == -4 && apply_poly(1.5, negate) == -1.5, "and to a polymorphic one");

    // Interchange.
    assert(triple(4) == 12, "constants folded into a signature");

    print("ok\n");
}
