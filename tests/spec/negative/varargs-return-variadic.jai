#import "Basic";

produce :: () -> ..int {
    return .[];
}

main :: () {
    produce();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `..`"
