#import "Basic";

main :: () {
    count: int;
    #insert "count = \"text\";";
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s64`, found `string`"
