// Checks the rules of docs/spec/basics/declarations.md.
#import "Basic";

// decl.1: file-level names may be used before their declaration.
EARLY :: LATE * 2;
LATE :: 21;

// decl.3: the example's forms.
LIMIT :: 4;
SCALE: float : 2.5;
Word :: u16;
answer: Word : 42;
counter := 10;
table: [LIMIT] int;
squares := #run make_squares();

make_squares :: () -> [4] int {
    result: [4] int;
    for 0..3 result[it] = it * it;
    return result;
}

Rec :: struct {
    TRUE: s32 : 1;
    LIM :: 3;
    Count :: 2;
    read :: (r: Rec) -> int {
        return r.v * LIM;
    }
    v: s32 = 9; @Hidden
    w: s32 = 5;
}

#assert size_of(Rec) == 8 "Rec must be 8 bytes";
#assert(size_of(Rec) == 8, "Rec must be 8 bytes");
#assert LIMIT == 4;

// Declaration order: top-level declarations may depend on declarations anywhere in the file.
uses_later_struct :: () -> int {
    value: Declared_Below;
    return value.n + declared_below_global;
}

Declared_Below :: struct {
    n := 6;
}

declared_below_global := 4;

// Globals: the top level holds constants, variables, enums, data, struct types and procedures, and a
// global variable has a constant address.
global_values: [3] int;
global_address := *global_values[1];

pair :: () -> int, string {
    return 3, "three";
}

triple :: () -> int, int, int {
    return 1, 2, 3;
}

OUTER_CONST :: 11;
outer_global := 5;

main :: () {
    // decl.1: a block constant is visible below its declaration.
    HOISTED :: 9;
    early_use := HOISTED + 1;

    assert(early_use == 10, "block constant");
    assert(EARLY == 42, "file-level order independence");

    // decl.3
    assert(SCALE == 2.5, "typed constant");
    #assert type_of(answer) == Word;
    assert(answer == 42, "alias-typed constant");
    counter += 1;
    assert(counter == 11, "mutable global");
    assert(table.count == 4, "constant array size");
    assert(squares[0] == 0 && squares[3] == 9, "#run global");

    // decl.4: local types, constants and procedures refer to the ones declared above them.
    Later :: 2;
    Count :: Later + 1;

    Local :: struct {
        values: [Count] int;
    }
    helper :: () -> int {
        return 10;
    }
    local_total :: () -> int {
        return helper() + Count;
    }

    l: Local;

    assert(l.values.count == 3, "local struct uses a constant above it");
    assert(local_total() == 13, "local procedure calls one above it");

    // decl.5: struct constants and procedures are namespace members.
    r: Rec;

    assert(Rec.Count == 2 && Rec.LIM == 3, "struct constants");
    assert(Rec.read(r) == 27, "struct procedure");

    // decl.6: a typed constant in a struct is not a field. Constants are listed in
    // `members` too, in declaration order, flagged CONSTANT, their values in constant_storage.
    assert(Rec.TRUE == 1, "constant member");
    info := type_info(Rec);

    assert(info.members.count == 6, "four constants, then v and w");
    fields := 0;
    for info.members if !(it.flags & .CONSTANT) fields += 1;

    assert(fields == 2, "only v and w are fields");
    true_member := info.members[0];

    assert(true_member.name == "TRUE" && true_member.type == type_info(s32), "TRUE is listed first");
    assert((cast(*s32) (info.constant_storage.data + true_member.offset_into_constant_storage)).* == 1, "its value");
    assert(info.members[3].name == "read" && info.members[3].type.type == .PROCEDURE, "procedures are listed");
    assert(info.members[4].name == "v" && !(info.members[4].flags & .CONSTANT), "then the fields");
    assert(size_of(Rec) == 8, "constants take no space");

    // decl.7: `---` declares without initialising.
    u: int = ---;
    u = 3;
    assert(u == 3, "uninitialised declaration");

    // decl.8: several declarations at once.
    a, b := 1, 2.5;

    #assert type_of(a) == int;
    #assert type_of(b) == float32;
    assert(a == 1 && b == 2.5, "multi-declaration");

    // decl.9: field defaults apply on declaration.
    assert(r.v == 9 && r.w == 5, "field defaults");

    // decl.11: nested procedures see enclosing constants, types and globals.
    LOCAL_CONST :: 4;

    Inner :: struct {
        n: int;
    }

    nested :: () -> int {
        i: Inner;
        i.n = LOCAL_CONST;
        return i.n + OUTER_CONST + outer_global;
    }

    assert(nested() == 20, "nested procedure");

    // decl.15: `a, b :: f();` binds every value.
    N, S :: pair();

    assert(N == 3 && S == "three", "multi-value constant");

    // decl.16: fewer names than values take the leading values.
    P, Q :: triple();

    assert(P == 1 && Q == 2, "leading values");

    // decl.17: `#run f()` keeps all values.
    // (The variable form `x, y, z := #run triple();` is pending: jaic repeats the first value.)
    X, Y, Z :: #run triple();

    assert(X == 1 && Y == 2 && Z == 3, "#run keeps every value");

    // decl.21: listed values go to the names in order.
    A, B: int : 1, 2;

    C, D :: "c", () -> int {
        return 4;
    };

    assert(A == 1 && B == 2 && C == "c" && D() == 4, "listed constants");

    // decl.18: both #assert forms run at compile time (the file-level ones above held).
    #assert Count == 3 "local constant";
    #assert(Later == 2, "parenthesized form");

    // decl.20: notes after a field.
    member := type_info(Rec).members[4];

    assert(member.name == "v" && member.notes.count == 1 && member.notes[0] == "Hidden", "field note");

    // Declaration forms: the name first, then the type, then the value.
    cbp: int;
    foo: int = 5;
    inferred := 2.5;

    assert(cbp == 0 && foo == 5 && inferred == 2.5);

    {
        #assert type_of(inferred) == float32;
    }

    // Type inference: the type is the type of the right-hand side and stays fixed; `=` assigns a new value.
    old := foo;
    old = 8;
    #assert type_of(old) == int;
    assert(old == 8 && foo == 5);

    // Mutable and immutable: `::` with no type between the colons infers the type.
    IMMUTABLE :: 12;

    assert(IMMUTABLE == 12);

    // Compound declarations: any number of names, each a declaration of its own.
    one, two, three := 1, 2.5, "three";

    #assert type_of(one) == int && type_of(two) == float32 && type_of(three) == string;
    assert(one == 1 && two == 2.5 && three == "three");
    two = 4.5;
    assert(two == 4.5 && one == 1);

    // Compound declarations: one expression can initialise several new variables.
    left, right := 1, "two";

    assert(left == 1 && right == "two");
    first_value, second_value := pair();

    assert(first_value == 3 && second_value == "three");

    // Initial values: a declaration without a value takes the type's default, and a struct runs its defaults.
    zero: int;
    nothing: string;
    flag: bool;

    assert(zero == 0 && nothing == "" && !flag);
    defaults: Rec;

    assert(defaults.v == 9);

    // Scope: an inner declaration with the name of an outer one hides it until the inner scope ends.
    hidden := 1;

    {
        hidden := 2;
        assert(hidden == 2);
    }

    assert(hidden == 1);

    // Declaration order: top-level declarations can use ones that come later in the file.
    assert(uses_later_struct() == 10);

    // Globals have a constant address; the address of a global does not change.
    assert(global_address == *global_values[1] && cast(*int) global_address == global_values.data + 1);

}
