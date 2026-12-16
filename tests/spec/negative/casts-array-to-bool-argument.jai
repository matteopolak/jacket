// An array is not converted to bool when passed to a procedure that takes bool.
#import "Basic";

enabled :: (flag: bool) -> bool {
    return flag;
}

main :: () {
    values := int.[1, 2];
    print("%\n", enabled(values));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `enabled`: argument of type `[2] s64` does not match parameter type `bool`"
