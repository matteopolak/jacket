// A type variable that only the return type mentions cannot be inferred.
#import "Basic";

make :: () -> $T {
    return 1;
}

main :: () {
    x := make();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `T`"
