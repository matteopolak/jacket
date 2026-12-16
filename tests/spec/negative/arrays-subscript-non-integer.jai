// An index must be an integer.
#import "Basic";

main :: () {
    values: [4] int;
    print("%\n", values["one"]);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "array index must be an integer, found string"
