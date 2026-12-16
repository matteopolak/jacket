#import "Basic";

main :: () {
    struct := 3;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`struct` is a keyword and cannot be declared"
