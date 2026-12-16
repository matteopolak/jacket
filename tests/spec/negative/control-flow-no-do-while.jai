// There is no do-while loop.
#import "Basic";

main :: () {
    i := 0;
    do {
        i += 1;
    } while i < 3;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `{`"
