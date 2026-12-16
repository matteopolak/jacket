// C-style declarations are refused.
#import "Basic";

main :: () {
    int count = 5;
    print("%\n", count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `count`"
