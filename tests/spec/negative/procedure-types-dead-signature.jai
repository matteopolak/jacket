// A procedure's signature is type-checked even when nothing calls the procedure.
#import "Basic";

never_called :: (a: Missing_Type) -> int {
    return 1;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `Missing_Type`"
