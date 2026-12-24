// Nested quick lambdas, and nested macros typed by their argument's code, are checked a number of
// times that grows with the depth, not doubling with each level.
#import "Basic";

m :: (x: $T, f: (T) -> $R) -> R {
    return f(x);
}

t :: (c: Code) -> c.type #expand {
    return #insert c;
}

// The same nesting in each instance has that instance's type.
show :: (x: $T) {
    y := t(t(t(x)));
    print("% %\n", type_of(y), y);
}

main :: () {
    print("%\n", m(1, a0 => m(a0, a1 => m(a1, a2 => m(a2, a3 => m(a3, a4 => m(a4, a5 => m(a5, a6 => m(a6, a7 => m(a7, a8 => m(a8, a9 => m(a9, a10 => m(a10, a11 => m(a11, a12 => m(a12, a13 => m(a13, a14 => m(a14, a15 => m(a15, a16 => m(a16, a17 => m(a17, a18 => m(a18, a19 => m(a19, a20 => m(a20, a21 => m(a21, a22 => m(a22, a23 => a23 + 1)))))))))))))))))))))))));

    x := 7;

    print("%\n", t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(t(x)))))))))))))))))))))))));

    show(1);
    show(2.5);
    show("three");
}

// test.stdout: "2\n7\ns64 1\nfloat32 2.5\nstring three\n"
// Ours: a compile time that does not double per level of nesting
