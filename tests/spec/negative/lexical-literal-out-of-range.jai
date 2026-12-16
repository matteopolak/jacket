#import "Basic";

main :: () {
    value: u8 = 256;
    print("%\n", value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant 256 does not fit in u8"
