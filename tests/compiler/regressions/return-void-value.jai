// `return v;` where `v` holds a `void` result returns nothing, from a macro or a procedure.
#import "Basic";

calls := 0;

bump :: () {
    calls += 1;
}

again :: () #expand {
    v := bump();
    return v;
}

once :: () {
    v := bump();
    return v;
}

main :: () {
    again();
    once();
    assert(calls == 2);
    print("%\n", calls);
}
