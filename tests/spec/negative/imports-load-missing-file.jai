#import "Basic";

#load "no_such_file_for_load.jai";

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "file `no_such_file_for_load.jai` does not exist"
