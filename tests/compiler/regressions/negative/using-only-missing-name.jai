// `only` asks for names by hand, so one the module does not have is an error.
using,only(sqrt, missing_name) M :: #import "Math";

main :: () {
    _ := sqrt(4.0);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "module `Math` has no exported member `missing_name`"
// Ours: a misspelled name in `using,only` is reported
