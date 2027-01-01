#import "Basic";

next :: () -> int {
    counter += 1;
    return counter;
}

counter: int;

main :: () {
    x := 3;

    assert(true, "side effect %", next());
    if x > 5 assert(true);

    check(x > 0);

    print("%\n", x);
}

// A macro's body is read like any other.
check :: (ok: bool) #expand {
    assert(ok);
}
