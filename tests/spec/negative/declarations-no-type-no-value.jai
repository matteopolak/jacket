// A declaration with neither a type nor a value cannot be typed.
#import "Basic";

main :: () {
    value :=;
    print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `;`"
