#import "Basic";

main :: () {
    text := "alpha" "beta";
    print("%\n", text);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found string literal"
