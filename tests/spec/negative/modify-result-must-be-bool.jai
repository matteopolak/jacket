// A block must return true or false.
#import "Basic";

f :: (a: $T) #modify {
    return 5;
} {}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `bool`"
