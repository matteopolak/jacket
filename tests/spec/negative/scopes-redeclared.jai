#import "Basic";

main :: () {
    total := 1;
    total := 2;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`total` is already declared in this scope"
