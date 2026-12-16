#import "Basic";

main :: () {
    value := 18446744073709551616;
    print("%\n", value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant 18446744073709551616 does not fit in s64"
