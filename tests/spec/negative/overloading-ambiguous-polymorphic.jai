// Two polymorphic candidates that score alike are ambiguous.
#import "Basic";

f :: (a: $T) -> int {
    return 1;
}

f :: (a: $T) -> int {
    return 2;
}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "ambiguous"
