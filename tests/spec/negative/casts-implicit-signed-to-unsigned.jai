// A signed integer does not convert to an unsigned one implicitly.
#import "Basic";

main :: () {
    signed: s32 = 5;
    unsigned: u32 = signed;
    print("%\n", unsigned);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `u32`, found `s32`"
