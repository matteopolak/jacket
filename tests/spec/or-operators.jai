// Conformance checks for docs/spec/expressions/or-operators.md. `or_else` and `or_return` are macros written
// in user code: the call arrives as code, and the macro reads the call's last return value.
#import "Basic";

// `or_else`: the call is taken as code and is not evaluated at the call site; when its second
// return value is false the default is the result.
or_else :: (call: Code, default: $T) -> T #expand {
    value, ok := #insert call;

    if !ok return default;

    return value;
}

// `or_return`: when the last return value of the wrapped call is false, the surrounding
// procedure returns; otherwise the result is the call's first value.
or_return :: (call: Code) -> int #expand {
    value, ok := #insert call;

    if !ok return,invoker 0, false;

    return value;
}

parse :: (text: string) -> int, bool {
    if text == "7" return 7, true;

    return 0, false;
}

evaluated := 0;

counted :: (ok: bool) -> int, bool {
    evaluated += 1;

    return 5, ok;
}

check_or_else :: () {
    // The result is the call's value, or the default when the second return value is false.
    assert(or_else(parse("7"), 99) == 7, "a true second value gives the value");
    assert(or_else(parse("x"), 99) == 99, "a false second value gives the default");

    // The argument is code: the call is evaluated once, inside the expansion.
    evaluated = 0;
    r := or_else(counted(true), 1);

    assert(r == 5 && evaluated == 1, "the call runs once");

    // Type checking stays intact: the result has the type of the call's first return value.
    typed := or_else(parse("7"), 0);

    #assert type_of(typed) == int;
}

// A procedure with return values that may be named or unnamed.
unnamed :: (text: string) -> int, bool {
    value := or_return(parse(text));

    return value + 1, true;
}

named :: (text: string) -> (result: int, ok: bool) {
    value := or_return(parse(text));

    return value + 2, true;
}

check_or_return :: () {
    a, ok_a := unnamed("7");
    _, ok_b := unnamed("x");

    assert(a == 8 && ok_a, "unnamed returns continue past a successful call");
    assert(!ok_b, "a false value returns from the surrounding procedure");

    c, ok_c := named("7");
    _, ok_d := named("x");

    assert(c == 9 && ok_c && !ok_d, "named return values behave the same");

    // The result can be assigned to a variable.
    e, ok_e := assigned("7");

    assert(e == 7 && ok_e, "the result is assignable");
}

assigned :: (text: string) -> int, bool {
    destination := 0;

    destination = or_return(parse(text));

    return destination, true;
}

main :: () {
    check_or_else();
    check_or_return();
    print("ok\n");
}
