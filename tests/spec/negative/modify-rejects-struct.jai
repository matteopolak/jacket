// A struct's block can refuse the polymorph with a message.
#import "Basic";

Positive :: struct(N: int) #modify {
    return N > 0, "N must be positive";
} {
    x: [N] int;
}

main :: () {
    p: Positive(-1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "N must be positive"
