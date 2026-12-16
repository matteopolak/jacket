// There is no logical XOR operator: `^` is the only exclusive-or and works on booleans.
#import "Basic";

main :: () {
    left := true;
    right := false;

    print("%\n", left ^^ right);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `^`"
