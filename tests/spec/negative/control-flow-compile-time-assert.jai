// A failed `#assert` is a compile error carrying the given message.
#import "Basic";

check :: () {
    #assert 1 == 2 "never";
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed: never"
