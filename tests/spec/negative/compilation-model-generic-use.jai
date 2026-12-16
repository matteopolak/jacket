// A flaw in a generic procedure's body is reported where the procedure is used.
#import "Basic";

describe :: (value: $T) {
    value.no_such_member();
}

main :: () {
    describe(5);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `s64` has no member `no_such_member`"
