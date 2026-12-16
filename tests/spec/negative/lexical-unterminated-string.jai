#import "Basic";

main :: () {
    text := "alpha;
    print("%\n", text);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unexpected character `\\`"
