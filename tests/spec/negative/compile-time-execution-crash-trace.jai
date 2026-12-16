// A failure inside `#run` is reported with a trace of the program's own procedures.
#import "Basic";

inner :: (v: int) {
    assert(v > 5, "too small");
}

outer :: () {
    inner(3);
}

#run outer();

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "error during compile-time execution: assertion failed: too small"
