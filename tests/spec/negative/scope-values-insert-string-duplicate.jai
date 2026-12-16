// Two inserted strings that declare procedures of one name and one parameter list clash in the
// second; the error is reported against the inserted text.
#import "Basic";

main :: () {
    #insert "same :: (a: int) -> int { return 1; }";
    #insert "same :: (a: int) -> int { return 2; }";
}

// test.mode: "check-fail"
// test.diagnostic_contains: "two procedures with this name have identical parameter types"
