#import "Basic";

Holder :: struct {
    value: int #no_reset;
}

main :: () {
    h: Holder;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#no_reset` marks a global variable, not a struct member"
