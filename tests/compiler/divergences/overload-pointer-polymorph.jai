// For a pointer argument, an overload taking `*$T` is more specific than one taking `$T`, so the call
// picks it instead of being ambiguous.

#import "Basic";

which :: (x: $T) -> string {
    return "value";
}

which :: (x: *$T) -> string {
    return "pointer";
}

main :: () {
    n := 5;
    a := which(n);
    b := which(*n);

    print("which(n) = % (want value)\n", a);
    print("which(*n) = % (want pointer)\n", b);
    assert(a == "value");
    assert(b == "pointer");
    print("ok\n");
}
