#import "Basic";

main :: () {
    print("%\n", later);
    later := 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `later`"
