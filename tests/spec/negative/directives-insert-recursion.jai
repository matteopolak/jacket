#import "Basic";

forever :: () #expand {
    #insert "forever();";
}

main :: () {
    forever();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "macro expansion is too deeply nested"
