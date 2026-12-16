#import "Basic";

Pt :: struct {
    x: int;
    y: int;
}

main :: () {
    pt: Pt;
    x := 1;
    using pt;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`x` is already declared in this scope"
