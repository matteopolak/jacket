// The explicit type of a constant is checked against its value.
#import "Basic";

MARGIN: s32 : "wide";

main :: () {
    print("%\n", MARGIN);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s32`, found `string`"
