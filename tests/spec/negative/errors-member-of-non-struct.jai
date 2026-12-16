#import "Basic";

main :: () {
    n := 5;
    print("%\n", n.value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `s64` has no member `value`"
