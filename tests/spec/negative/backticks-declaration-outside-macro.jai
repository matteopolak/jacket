// A backtick on a declaration outside a macro has no caller to reach.

main :: () {
    `count := 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "backtick names are only valid inside macros"
