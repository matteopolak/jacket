#import "Basic";

main :: () {
    using 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use `using` on constant 5 of type s64"
