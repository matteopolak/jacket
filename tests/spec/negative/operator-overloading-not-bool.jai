// An overloaded `!` returns a `bool`.
#import "Basic";

V :: struct {
    x: int;
}

operator ! :: (v: V) -> int {
    return 7;
}

main :: () {
    a: V;
    print("%\n", !a);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "operator ! must return bool"
