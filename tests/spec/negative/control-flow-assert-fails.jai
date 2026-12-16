// A failed `assert` stops the program and reports its position.
#import "Basic";

main :: () {
    assert(1 + 1 == 3, "arithmetic broke");
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "assertion failed: arithmetic broke"
