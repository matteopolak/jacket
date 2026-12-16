#import "Basic";
#import,file "../modules/Spec_Imports_Single.jai";
#import,file "../modules/Spec_Imports_Second.jai";

main :: () {
    print("%\n", shared_name());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Procedure call matches 2 possible overloads: `shared_name` is ambiguous for these arguments."
