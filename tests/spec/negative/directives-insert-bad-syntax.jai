#import "Basic";

main :: () {
    #insert "x := ;";
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `;`"
