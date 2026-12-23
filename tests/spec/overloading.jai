// Conformance checks for docs/spec/procedures/overloading.md.
#import "Basic";

// Overloaded procedures: procedures share a name and differ by their argument types.
kind :: (a: int) -> string {
    return "int";
}

kind :: (a: float) -> string {
    return "float";
}

kind :: (a: string) -> string {
    return "string";
}

kind :: (a: bool, b: bool) -> string {
    return "two bools";
}

kind :: (a: [] int) -> string {
    return "view";
}

// Overload sets as values: a procedure-typed target picks the overload of that type.
pick :: (a: s32) -> int {
    return 32;
}

pick :: (a: s64) -> int {
    return 64;
}

// Resolution: a candidate whose types do not match is dropped, and the rest still compete.
only_float :: (a: float, b: float) -> string {
    return "floats";
}

only_float :: (a: string, b: string) -> string {
    return "strings";
}

only_float :: (a: int) -> string {
    return "one int";
}

// Scoring: a non-polymorphic candidate beats a polymorphic one, and the fewer implicit casts win.
score :: (a: $T) -> string {
    return "polymorphic";
}

score :: (a: int) -> string {
    return "int";
}

score :: (a: s16) -> string {
    return "s16";
}

score :: (a: [] int) -> string {
    return "view of int";
}

// An untyped number may take the `u64` overload although it also fits the `u16` one.
bar :: (a: u64) -> int {
    return 3;
}

bar :: (a: u16) -> int {
    return 1;
}

// Imported modules that define one name contribute separate overloads to a single set.
#import,string "merged :: (a: int) -> string { return \"first module\"; }";
#import,string "merged :: (a: string) -> string { return \"second module\"; }";

// Polymorphic overloads: resolution returns the instance that the call then uses.
width_of :: (a: $T) -> int {
    return size_of(T);
}

width_of :: (a: string) -> int {
    return 0;
}

// Overloads of one name can sit in a scope other than the global one.
local_overloads :: () -> string {
    f :: (a: int) -> string {
        return "local int";
    }
    f :: (a: string) -> string {
        return "local string";
    }

    return join_two(f(1), f("x"));
}

join_two :: (a: string, b: string) -> string {
    return tprint("%/%", a, b);
}

// An alias of an overloaded name is the same set; constants add entries to a set.
alias_of_kind :: kind;

extra :: (a: s8) -> string {
    return "s8";
}

extra :: (a: s16) -> string {
    return "s16 extra";
}

joined :: extra;
joined :: kind;

// The same name in an inner scope adds to the outer set.
// jailint: allow(unused_parameter): the parameter type is what this overload is for.
shadow :: (a: int) -> string {
    return "outer";
}

shadowing :: () -> string {
    shadow :: (a: string) -> string {
        return "inner";
    }

    return join_two(shadow("x"), shadow(1));
}

// At file scope the order does not matter, and in a body a single procedure may be called
// before its declaration.
ordered :: (x: float) -> int {
    return 1;
}

call_ordered :: () -> int {
    return ordered(1);
}

ordered :: (x: int) -> int {
    return 2;
}

main :: () {
    assert(call_ordered() == 2);
    assert(declared_below() == 3);

    declared_below :: () -> int {
        return 3;
    }

    // Overloaded procedures.
    assert(kind(1) == "int" && kind(1.5) == "float" && kind("s") == "string", "by argument type");
    assert(kind(true, false) == "two bools", "by argument count");
    assert(kind(int.[1, 2]) == "view", "by array type");

    // Where overloads may be declared.
    assert(local_overloads() == "local int/local string", "overloads in a local scope");

    // Overload sets: the target type selects, and the selection is static.
    f32: (s32) -> int = pick;
    f64: (s64) -> int = pick;

    assert(f32(1) == 32 && f64(1) == 64, "a procedure-typed target selects the overload");
    asked: s64 = 3;

    assert(pick(asked) == 64, "the value's type, not its run-time content, selects");
    assert(alias_of_kind(2) == "int" && joined(2) == "int" && joined(cast(s8) 1) == "s8", "an alias is the same set");

    // Overload resolution.
    assert(only_float(1.0, 2.0) == "floats" && only_float("a", "b") == "strings" && only_float(1) == "one int", "mismatched candidates are dropped");

    // Scoring.
    assert(score(1) == "int", "a concrete candidate beats the polymorphic one");
    assert(score(2.5) == "polymorphic", "the polymorphic one takes what no other does");
    s: s16 = 3;

    assert(score(s) == "s16", "an exact match beats a widening");
    view: [] int = int.[1];

    assert(score(view) == "view of int", "the concrete view beats the polymorphic candidate");

    assert(bar(10) == 3, "an untyped literal can select the u64 overload over the u16 one");

    assert(merged(1) == "first module" && merged("s") == "second module", "modules add overloads to one set");

    // Polymorphic overloads return the instance the call uses.
    assert(width_of(1) == 8 && width_of(cast(u8) 1) == 1 && width_of("s") == 0, "instances and plain overloads");

    // Candidates come from every scope visible from the call.
    assert(shadowing() == "inner/outer", "overloads of every visible scope compete");

    print("ok\n");
}
