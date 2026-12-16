#import "Basic";

Isolated :: #import,file "../modules/Spec_Imports_Isolated.jai";

program_global := 4;

main :: () {
    print("%\n", Isolated.reads_program_global());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `program_global`"
