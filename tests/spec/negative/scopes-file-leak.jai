#import "Basic";
#load "scopes-file-leak/other.jai";

leak :: () -> int {
    return other_private;
}

main :: () {
    print("%\n", leak());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `other_private`"
