#import "Basic";

needs_value :: () -> int {
    return;
}

main :: () {
    needs_value();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "missing return value"
