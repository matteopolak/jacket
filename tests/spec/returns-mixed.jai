// A `return` writes a result without a name by position, and may name the others.
#import "Basic";

both :: () -> (int, b: int) {
    return 1, b = 2;
}

defaulted :: () -> (int, b: int = 5) {
    return 1;
}

wide :: () -> ([3] int, string, b: [3] int) {
    v: [3] int = .[1, 2, 3];
    return v, "three", b = v;
}

deferred :: () -> (int, b: int) {
    n := 3;
    defer n += 100;
    return n, b = n;
}

both_macro :: () -> (int, b: int) #expand {
    return 1, b = 2;
}

defaulted_macro :: () -> (int, b: int = 5) #expand {
    return 1;
}

plain_macro :: () -> (int, int) #expand {
    return 7, 8;
}

check :: () {
    a, b := both();

    print("% %\n", a, b);
    c, d := defaulted();

    print("% %\n", c, d);
    e, f := both_macro();

    print("% %\n", e, f);
    g, h := defaulted_macro();

    print("% %\n", g, h);
    i, j := plain_macro();

    print("% %\n", i, j);
    k, l := deferred();

    print("% %\n", k, l);
    m, n, o := wide();

    print("% % %\n", m, n, o);
}

main :: () {
    check();
}

// test.stdout: "1 2\n1 5\n1 2\n1 5\n7 8\n3 3\n[1, 2, 3] three [1, 2, 3]\n"
