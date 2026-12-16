// `if` is a statement. The expression form is `ifx`.
#import "Basic";

main :: () {
    flag := true;
    x := if flag then 1 else 2;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `flag`"
