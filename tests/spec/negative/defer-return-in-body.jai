#import "Basic";

main :: () {
    defer {
        return;
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`return` is not allowed in a deferred statement"
