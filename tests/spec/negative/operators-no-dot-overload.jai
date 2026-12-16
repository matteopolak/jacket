// The dot operator cannot be overloaded.
#import "Basic";

V :: struct {
    x: int;
}

operator . :: (v: V, name: string) -> int {
    return 1;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected identifier after `.`"
