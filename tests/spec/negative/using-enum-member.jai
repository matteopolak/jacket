#import "Basic";

Pt :: struct {
    x: int;
}

Mode :: enum {
    A;
    using pt: Pt;
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected identifier as enum member name, found `:`"
