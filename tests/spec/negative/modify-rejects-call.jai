// A block that returns false rejects the call, and its message is reported.
#import "Basic";

positive :: ($n: int) -> int #modify {
    return n > 0, "n must be positive";
} {
    return n;
}

main :: () {
    positive(-1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "n must be positive"
