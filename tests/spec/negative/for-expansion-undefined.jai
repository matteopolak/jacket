#import "Basic";

Bag :: struct {
    count: int;
}

main :: () {
    b: Bag;
    for b print("%\n", it);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no `for_expansion` is visible for iterating over Bag"
