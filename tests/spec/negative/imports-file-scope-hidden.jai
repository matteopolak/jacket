#import "Basic";

Counter :: #import,dir "../modules/Spec_Imports_Counter";

main :: () {
    print("%\n", Counter.file_secret);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "module `../modules/Spec_Imports_Counter` has no exported member `file_secret`"
