#import "Basic";

Big :: struct {
    a: u8 #align 1638234;
}

main :: () {
    b: Big;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "alignment 1638234 is out of range (0 to 4096)"
