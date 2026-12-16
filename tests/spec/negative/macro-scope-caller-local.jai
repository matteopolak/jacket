#import "Basic";

read_counter :: () -> int #expand {
    return counter;
}

main :: () {
    counter := 5;
    print("%\n", read_counter());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `counter`"
