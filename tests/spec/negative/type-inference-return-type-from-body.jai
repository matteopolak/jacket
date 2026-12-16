#import "Basic";

doubled :: (x: int) {
    return x * 2;
}

main :: () {
    doubled(2);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "too many return values (procedure returns 0)"
