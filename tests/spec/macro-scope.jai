// Spec conformance: docs/spec/macros/macro-scope.md
#import "Basic";

uses := 0;

// Expansion: the macro's code is copied to the call site, and each use is expanded separately.
count_use :: () #expand {
    local_counter := 1;
    uses += local_counter;
}

// Hygiene: names local to a macro cannot clash with names at the call site.
uses_temp :: (value: int) -> int #expand {
    temp := value * 2;
    return temp + 1;
}

// A value held inside a macro is hidden from the code the macro inserts.
run_code :: (code: Code) -> int #expand {
    secret := 100;
    #insert code;
    return secret;
}

// A `caller` scope parameter reaches the caller's names; a backtick declaration puts a name there.
bump_caller :: (by: int, caller := #scope_caller) #expand {
    caller.counter += by;
}

declare_in_caller :: () #expand {
    `declared_by_macro := 31;
}

// Exports across nested expansions: a declaration made with a backtick in an inner macro
// reaches the outer macro's caller only through backticks at each level.
inner_declares :: () #expand {
    `deep_name := 5;
}

outer_declares :: () #expand {
    inner_declares();
    `outer_name := deep_name + 1;
}

// Return: in a macro body it leaves the macro; `return,invoker` leaves the outer procedure.
inner_return :: (v: int) -> int #expand {
    if v > 5 return v * 2;
    return v;
}

leaves_caller :: (v: int) #expand {
    if v > 5 return,invoker v * 100;
}

caller_with_early_exit :: (v: int) -> int {
    leaves_caller(v);
    return v;
}

// Names the macro body sees: the macro's own and the global scope, not the call site's locals.
GLOBAL_STEP :: 10;

uses_global :: (v: int) -> int #expand {
    return v + GLOBAL_STEP;
}

// A macro declared inside a function sees that function's constants and variables.
enclosing :: () -> int {
    base :: 7;
    extra := 100;

    add_base :: (v: int) -> int #expand {
        return v + base + extra;
    }

    return add_base(1);
}

// Macros can contain macros: an expansion may itself expand another macro.
double_use :: () #expand {
    count_use();
    count_use();
}

// A macro can place declarations of a type into the calling scope.
Thing :: struct {
    n: int;
}

insert_member :: () #expand {
    `thing: Thing;
    thing.n = 4;
}

main :: () {
    counter := 0;

    // Each use is expanded separately.
    count_use();
    count_use();
    assert(uses == 2);
    double_use();
    assert(uses == 4);

    // Hygiene: the macro's `temp` does not clash with the caller's.
    temp := 5;

    assert(uses_temp(3) == 7 && temp == 5);

    // The macro's `secret` is not visible to the inserted code; the caller's is.
    secret := 1;

    assert(run_code(#code secret += 1) == 100 && secret == 2);

    // Backticks.
    bump_caller(3);
    bump_caller(4);
    assert(counter == 7);

    declare_in_caller();
    assert(declared_by_macro == 31);

    outer_declares();
    assert(outer_name == 6);

    // Return.
    assert(inner_return(3) == 3 && inner_return(8) == 16);
    assert(caller_with_early_exit(3) == 3 && caller_with_early_exit(9) == 900);

    // Name lookup in the body.
    assert(uses_global(5) == 15);
    assert(enclosing() == 108);

    insert_member();
    assert(thing.n == 4);
}
