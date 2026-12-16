#import "Basic";

Mode :: enum {
    A;
    B;
    pick :: () -> int { return 1; }
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "enum value must be an integer constant, found a procedure"
