// A declaration ends with a semicolon.
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

limit := 4
main :: () {
    print("%\n", limit);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `main`"
