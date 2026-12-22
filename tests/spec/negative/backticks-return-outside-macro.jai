// A backticked `return` outside a macro has no caller to return from.

main :: () {
    `return;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "backtick names are only valid inside macros"
