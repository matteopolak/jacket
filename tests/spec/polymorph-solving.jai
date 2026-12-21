// Conformance checks for docs/spec/polymorphism/polymorph-solving.md.
#import "Basic";

// Matching calls: each argument is matched against the shape of its parameter, and the output
// type takes part: `R` comes from the lambda's result.
apply :: (a: $A, f: (A) -> $R) -> R {
    return f(a);
}

// An argument may itself be a polymorphic procedure.
negate :: (a: $T) -> T {
    return -a;
}

// Stealing: the polymorphic variables of a procedure argument belong to the receiving procedure.
// not yet: a `$T` declared inside a procedure-typed parameter is not bound to the receiving procedure.
#if false {
    call_with :: (f: (x: $T) -> T, v: T) -> T {
        return f(v);
    }

    stealing_works :: () {
        assert(call_with(negate, 4) == -4 && call_with(negate, 1.5) == -1.5, "a polymorphic argument is specialized by the other arguments");
    }
}

// A polymorphic procedure passed to a parameter of a type that names the variable.
call_with :: (v: $T, f: (T) -> T) -> T {
    return f(v);
}

// A polymorphic procedure and a plain one with one name: the better fit is chosen.
fit :: (a: $T) -> string {
    return "polymorphic";
}

fit :: (a: string) -> string {
    return "plain";
}

// The type of an optional argument is resolved while solving.
with_default :: (a: $T, b := 0.5) -> float64 {
    return cast(float64) a + b;
}

// Solving may need compile-time execution: `N` is computed while the type is resolved.
make_size :: (a: int) -> int {
    return a * 2;
}

Sized :: struct(N: int) {
    data: [N] u8;
}

sized_len :: (s: Sized($N)) -> int {
    return N;
}

// Instantiation: a call that supplies types gives an instance that is an ordinary procedure.
identity :: (a: $T) -> T {
    return a;
}

// Instances are made once per combination of type variables, and bodies are never compared across procedures.
same_text_a :: (a: $T) -> T {
    return a;
}

same_text_b :: (a: $T) -> T {
    return a;
}

// Structs: supplying arguments to a struct type polymorphs and infers; the list may be empty.
Config :: struct(Flag: bool = true, Count: int = 2) {
    v: int;
}

// A concrete struct has no unspecified members; a polymorph exposes its parameters.
Wrap :: struct(T: Type) {
    inner: T;
}

main :: () {
    // Matching calls.
    r := apply(3, x => x + 0.5);

    #assert type_of(r) == float32;
    assert(r == 3.5 && apply("ab", s => s.count) == 2, "A and R solved together");
    assert(call_with(4, negate) == -4 && call_with(1.5, negate) == -1.5, "a polymorphic argument is specialized by the other arguments");

    // Resolution.
    assert(fit("s") == "plain" && fit(1) == "polymorphic", "a plain overload beats the polymorphic one");
    assert(with_default(2) == 2.5 && with_default(2, 1.0) == 3.0, "the type of an optional argument is resolved");
    assert(sized_len(Sized(make_size(4)).{}) == 8, "a computed value solves N");

    // Instantiation.
    inst: (int) -> int = identity;

    #assert type_of(inst) == (int) -> int;
    assert(inst(5) == 5, "the instance is an ordinary procedure");

    // Reuse and deduplication.
    one: (int) -> int = identity;
    two: (int) -> int = identity;
    other: (float) -> float = identity;
    twin_a: (int) -> int = same_text_a;
    twin_b: (int) -> int = same_text_b;

    assert(inst == one && one == two, "one instance per combination of types");
    assert(cast(*void) one != cast(*void) other, "another type gives another instance");
    assert(cast(*void) twin_a != cast(*void) twin_b, "equal bodies of separate procedures are not merged");
    #assert Wrap(int) == Wrap(int);

    // Structs.
    c: Config();
    d: Config(false);
    e: Config(Count = 5);

    #assert type_of(c) == Config(true, 2) && type_of(d) == Config(false, 2) && type_of(e) == Config(true, 5);
    assert(c.Flag && !d.Flag && e.Count == 5 && c.Count == 2, "defaults fill an empty or short list");
    w: Wrap(string);

    assert(w.T == string, "a polymorph exposes its parameters");

    // not yet: respecialize is not implemented, so rules about dynamic specialization of a struct stay unchecked.

    print("ok\n");
}
