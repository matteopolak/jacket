#import "Basic";

main :: () {
    first := 1
    second := 2;
    print("%\n", first + second);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `second`"
