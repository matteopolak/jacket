#import "Basic";
#import "Spec_Imports_No_Such_Module";

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "module `Spec_Imports_No_Such_Module` not found"
