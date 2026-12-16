// Values of different types, other than two numbers, cannot be compared.
#import "Basic";

main :: () {
    count := 3;
    if count == "three" print("equal\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: `s64` and `string` cannot be combined"
