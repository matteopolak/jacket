// The language does not generate `==` for structs.
#import "Basic";

V :: struct {
    x: int;
}

main :: () {
    a, b: V;
    c := a == b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no `operator ==` for `V` and `V`"
