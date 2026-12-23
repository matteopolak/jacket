// Conformance checks for docs/spec/polymorphism/modify.md.
#import "Basic";

// Placement and evaluation: the block sits between the header and the body and runs for each call
// that is type checked, with the type under inspection passed in.
accept_all :: (a: $T) -> int #modify {
    return true;
} {
    return 1;
}

only_integers :: (a: $T) -> int #modify {
    info := cast(*Type_Info) T;
    return info.type == .INTEGER;
} {
    return 2;
}

// An overload whose block rejects the call leaves the others to take it.
describe :: (a: $T) -> string #modify {
    return (cast(*Type_Info) T).type == .INTEGER;
} {
    return "integer";
}

describe :: (a: string) -> string {
    return "other";
}

// Return values: `true` accepts, `false` rejects, and a message goes with the rejection.
positive :: ($n: int) -> int #modify {
    return n > 0, "n must be positive";
} {
    return n;
}

// A modify directive names a procedure; here a macro that returns from the block.
ModifyRequire :: (t: Type, kind: Type_Info_Tag) #expand {
    return,invoker(cast(*Type_Info) t).type == kind, tprint("T must be %", kind);
}

enum_only :: (t: $T) -> int #modify ModifyRequire(T, .ENUM) {
    return 3;
}

// Several blocks run in the order written, each seeing what the ones before left.
chained :: (x: $T) -> int
#modify {
    if T == s8 T = s32;
}

#modify {
    if T == s32 T = s64;
}

#modify {
    return T == s64, "not wide";
}

{
    return size_of(T);
}

Chained :: struct(N: int)
#modify {
    N += 1;
}

#modify {
    N *= 2;
}

{
    values: [N] u8;
}

// A modify procedure named alone: parameters take the variables of the same name, and a pointer
// parameter may change its variable.
widen_bytes :: (T: *Type) -> bool, string {
    if T.* == u8 T.* = u32;

    return T.* == u32, "T must be a byte or u32";
}

is_integer :: (T: Type) -> bool {
    return (cast(*Type_Info) T).type == .INTEGER;
}

// A call of a `bool` procedure answers as the block would: `false` leaves the other overload.
kind_of :: (x: $T) -> string #modify is_integer(T) {
    return "integer";
}

is_float :: (T: Type) -> bool {
    return (cast(*Type_Info) T).type == .FLOAT;
}

kind_of :: (x: $T) -> string #modify is_float(T) {
    return "other";
}

by_name :: (x: $T) -> int #modify widen_bytes {
    return size_of(T);
}

Color :: enum {
    RED;
    GREEN;
}

// A modify block can supply a type the caller left unspecified.
widen :: (x: $T) -> $R #modify {
    R = float64;
} {
    return cast(R) x;
}

// Polymorph variables: the block can re-declare a type variable or a baked value, and the rest of
// the call uses the changed value.
promote :: (x: $T) -> T #modify {
    if T == s8 T = s64;
} {
    return x;
}

forced :: ($x := false) -> s64 #modify {
    x = true;
    return true;
} {
    #if x return 1;
    else return 0;
}

doubled :: ($n := 2) -> s64 #modify {
    n *= 2;
    return true;
} {
    return n;
}

// `n` is visible to the block only in the instances that baked it; `twice(v)` does not run it.
twice :: ($$n: int) -> int #modify {
    return n < 100, "n is too large to bake";
} {
    return n * 2;
}

// The block sees the type a parameter's default binds when the call omits the argument.
is_number :: (T: Type) -> bool {
    info := cast(*Type_Info) T;

    return info.type == .INTEGER || info.type == .FLOAT;
}

add :: inline ($$first: $T = 0.0, $$second: $U = 0.0) -> float64 #modify {
    return is_number(T) && is_number(U);
} {
    return cast(float64) first + cast(float64) second;
}

// Structs: the block is plain code whose result admits or refuses the polymorph, and it may change
// the struct's parameters; the final values select the instance.
Holder :: struct(N: int, T: Type)
#modify {
    if N < 8 N = 8;
    if T == u8 T = u16;
    return true;
}

{
    values: [N] T;
}

Positive :: struct(N: int) #modify {
    return N > 0, "N must be positive";
} {
    x: [N] int;
}

// Constraints: a block inspects the type parameters and decides whether the constraints hold.
Pair :: struct(A: Type, B: Type) #modify {
    return A == B;
} {
    first: A;
    second: B;
}

// A struct named through a pointer by `#add_context` has its block run once `Context` is complete;
// the block may reject or accept the arguments as written.
Ring :: struct(T: Type) #modify {
    return T != void, "T must not be void";
} {
    items: [4] T;
}

Entry :: struct {
    id: int;
}

#add_context ring: *Ring(Entry);

main :: () {
    assert(kind_of(1) == "integer" && kind_of(1.5) == "other", "#modify check(T) rejects on false");
    // Placement and evaluation.
    assert(accept_all(1) == 1 && accept_all("s") == 1, "a block returning true accepts the call");
    assert(only_integers(5) == 2, "the block sees the type of the argument");
    assert(describe(3) == "integer" && describe("s") == "other", "a rejecting block lets another overload take the call");

    // Return values.
    assert(positive(3) == 3, "true accepts the polymorph");
    assert(enum_only(Color.RED) == 3, "a modify procedure can check the type");

    // A type the caller left unspecified.
    w := widen(5);

    assert(type_of(w) == float64 && w == 5.0, "the block binds the return type variable");

    // Re-declaring polymorph variables.
    p := promote(cast(s8) 5);

    #assert type_of(p) == s64;
    assert(forced() == 1 && forced(false) == 1, "the block changes a baked value");
    assert(doubled() == 4 && doubled(5) == 10, "the rest of the call uses the changed value");
    v := 3;

    assert(twice(4) == 8 && twice(v) == 6, "the block runs only for calls that bake");

    // Defaults.
    value: float32 = 1.5;

    assert(add() == 0 && add(value) == 1.5 && add(2, 3) == 5 && add(value, 0.25) == 1.75, "defaults bind types for the block");

    // Structs.
    a: Holder(3, float);
    b: Holder(8, float);
    c: Holder(20, u8);

    assert(a.N == 8 && a.values.count == 8, "the block changes struct parameters");
    assert(type_of(a) == type_of(b), "the final values select the instance");
    assert(c.T == u16 && c.values.count == 20, "a type parameter can change too");
    pos: Positive(2);

    assert(pos.x.count == 2, "a struct block can accept");
    #assert size_of(Holder(1, u8)) == 16;

    // Constraints.
    same: Pair(int, int);

    assert(same.first == 0 && same.second == 0, "a struct block admits equal types");

    // Chained and named blocks.
    assert(chained(cast(s8) 1) == 8, "every #modify block runs, in order");
    chain: Chained(3);

    assert(chain.values.count == 8, "a struct's blocks run in order too");
    assert(by_name(cast(u8) 1) == 4 && by_name(cast(u32) 1) == 4, "#modify name calls the procedure");

    // A struct named by `#add_context` through a pointer.
    storage: Ring(Entry);

    context.ring = *storage;
    context.ring.items[1].id = 7;
    assert(storage.items[1].id == 7, "a block that accepts as written works under #add_context");

    print("ok\n");
}
