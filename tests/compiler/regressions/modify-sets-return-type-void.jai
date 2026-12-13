// A `#modify` that sets a return-type variable to `void` binds it: the procedure returns nothing.
#import "Basic";
#import "Compiler";

calls := 0;

bump :: () {
    calls += 1;
}

twice :: (x: int) -> int {
    return x * 2;
}

timed :: ($fn: Code) -> $RET #modify {
    root := compiler_get_nodes(fn);
    if !root.type return false;
    RET = get_type(root.type);
    return true;
} #expand {
    return #insert fn;
}

main :: () {
    timed(bump());
    timed(bump());
    n := timed(twice(21));

    assert(calls == 2);
    assert(n == 42);
    print("% %\n", calls, n);
}
