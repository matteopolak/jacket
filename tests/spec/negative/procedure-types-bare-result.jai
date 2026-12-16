// A procedure type used as a result needs parentheses before the body.
#import "Basic";

f :: (a: int) -> int {
    return a;
}

make :: () -> (int, int) -> int {
    return f;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "a procedure type in a return type must be parenthesised"
