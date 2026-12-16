// A variable cannot be used above its declaration.
#import "Basic";

main :: () {
    print("%\n", early);
    early := 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `early`"
