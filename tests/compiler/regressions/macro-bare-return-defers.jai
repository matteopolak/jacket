// A `return` that writes no values in a macro runs the deferred statements before the named
// results are read, as it does in a procedure.
// Ours: a macro's named results and `defer` behave as a procedure's do.
#import "Basic";

in_macro :: () -> (first: int = 5, second: int) #expand {
    defer first += 1;
    defer second += 1;
    second = 2;
    return;
}

in_procedure :: () -> (first: int = 5, second: int) {
    defer first += 1;
    defer second += 1;
    second = 2;
    return;
}

main :: () {
    a, b := in_macro();
    c, d := in_procedure();

    assert(a == 6 && b == 3, "macro returned % %", a, b);
    assert(c == 6 && d == 3, "procedure returned % %", c, d);
    print("ok\n");
}
