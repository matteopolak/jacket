// An overload set with no target type cannot be stored in a variable.
#import "Basic";

over :: (a: s32) {}
over :: (a: s64) {}

main :: () {
    v := over;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "ambiguous overloaded procedure used as a value"
