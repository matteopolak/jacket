// compile-time-execution.md, "Compilation modes": an error in module code appears when the program first uses
// that code.
Partly_Wrong :: #import,file "../modules/Spec_Unused_Error.jai";

main :: () {
    Partly_Wrong.unsound();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `s64`, found `string`"
