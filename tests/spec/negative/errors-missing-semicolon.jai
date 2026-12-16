#import "Basic";

main :: () {
    count := 1
    print("%\n", count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `print`"
