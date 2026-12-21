// Spec conformance: docs/spec/procedures/entry-point.md
#import "Basic";

ran_main := false;

// A procedure named `main` declared in a nested scope is not the entry point.
unrelated :: () {
    main :: () {
        assert(false, "a nested `main` is not the entry point");
    }
}

// The entry point is the global `main` that takes no arguments and returns no values; the
// generated entry point calls it once and halts when it returns.
main :: () {
    assert(!ran_main, "main runs once");
    ran_main = true;
    unrelated();
    assert(type_of(main) == () -> void, "main takes no arguments and returns nothing");
}
