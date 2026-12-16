#import "Basic";

Small :: enum u8 {
    A;
    B :: 300;
}

main :: () {
    s: Small;
    print("%\n", s);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "enum value 300 is out of range for the enum's type `u8`"
