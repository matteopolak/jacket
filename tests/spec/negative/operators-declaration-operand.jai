// A declaration cannot be the right operand of a binary operator.
#import "Basic";

main :: () {
    x := 1 + y := 2;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `:=`"
