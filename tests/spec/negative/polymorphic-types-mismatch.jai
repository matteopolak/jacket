// `$T` fixes the type that the other parameters check.
#import "Basic";

add :: (p: $T, q: T) -> T {
    return p + q;
}

main :: () {
    add(1, "s");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "does not match parameter type `string`"
