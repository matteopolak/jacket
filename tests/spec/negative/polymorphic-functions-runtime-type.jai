// A type cannot be decided at compile time from a value that is only known at run time.
#import "Basic";

make :: ($T: Type) -> T {
    return 0;
}

main :: () {
    t := int;
    x := cast(bool) 1;

    if x t = float;

    v := make(t);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "must be a compile-time constant"
