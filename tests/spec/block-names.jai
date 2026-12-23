// Spec conformance: docs/spec/basics/scopes.md
#import "Basic";

K :: 7;
Shadowed := 3;

describe :: (v: int) -> string {
    return "int";
}

const_k :: () #expand {
    `K :: 5;
}

add_overload :: () #expand {
    `describe :: (v: string) -> string {
        return "string";
    }
}

var_shadow :: () #expand {
    `Shadowed := 9;
}

declare_deep :: () #expand {
    `DEEP :: 1;
}

declare_twice :: () #expand {
    declare_deep();
    assert(DEEP == 1);
    `OUTER :: 2;
}

Pair :: struct {
    values: [2] int;
}

for_expansion :: (pair: Pair, body: Code, flags: For_Flags) #expand {
    for i: 0..1 {
        `it := pair.values[i];
        `it_index := i;
        #insert body;
    }
}

// Code above the macro sees the name when nothing above resolved the outer one.
used_after :: () {
    const_k();
    assert(K == 5);
}

// A procedure called above the macro, whose body nothing has checked yet, sees it too.
called_above :: () {
    assert(show() == 5);
    const_k();

    show :: () -> int {
        return K;
    }
}

// A nested block that looked the name up in its own declaration does not count for the outer one.
own_in_nested :: () {
    {
        K :: 1;
        assert(K == 1);
    }

    const_k();
    assert(K == 5);
}

// A use in a sibling block is that block's.
sibling :: () {
    {
        const_k();
        assert(K == 5);
    }

    assert(K == 7);
}

overloads :: () {
    assert(describe(1) == "int");
    add_overload();
    assert(describe("a") == "string" && describe(1) == "int");
}

variables :: () {
    assert(Shadowed == 3);
    var_shadow();
    assert(Shadowed == 9);

    x := 1;

    {
        assert(x == 1);
        x := 2;
        assert(x == 2);
    }

    #insert "{ assert(Shadowed == 9); Shadowed := 4; assert(Shadowed == 4); }";
    #insert "K2 := K; K := 8; assert(K2 == 7 && K == 8);";
}

inserted_unused :: () {
    #insert "K :: 6;";
    assert(K == 6);
}

nested_expansion :: () {
    declare_twice();
    assert(OUTER == 2);
}

loop_names :: () {
    pair: Pair;
    pair.values = .[4, 5];
    total := 0;

    for pair {
        total += it + it_index;
    }

    assert(total == 10);
}

// A `#if` may declare a name the block has not used, or has only used since.
static_declares :: () {
    #if true {
        K :: 5;
    }

    assert(K == 5);

    #if K == 5 {
        L :: K + 1;
    }

    assert(L == 6);
}

// A branch that is not taken declares nothing, a `#if` may add an overload, and a variable it
// declares shadows from there on.
static_others :: () {
    assert(K == 7 && Shadowed == 3 && describe(1) == "int");

    #if false {
        K :: 5;
    } else {
        describe :: (v: bool) -> string {
            return "bool";
        }
    }

    #if true {
        Shadowed := 2;
    }

    assert(K == 7 && Shadowed == 2);
    assert(describe(true) == "bool" && describe(1) == "int");
}

// A block inside a `#if` branch keeps its own names.
static_nested :: () {
    assert(K == 7);

    #if true {
        {
            K :: 1;
            assert(K == 1);
        }
    }

    assert(K == 7);
}

main :: () {
    static_declares();
    static_others();
    static_nested();
    used_after();
    called_above();
    own_in_nested();
    sibling();
    overloads();
    variables();
    inserted_unused();
    nested_expansion();
    loop_names();
}
