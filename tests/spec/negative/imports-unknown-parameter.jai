#import "Basic";

Counter :: #import,dir "../modules/Spec_Imports_Counter"(NO_SUCH = 1);

main :: () {
    print("%\n", Counter.count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "argument `NO_SUCH` is not a parameter of this module"
