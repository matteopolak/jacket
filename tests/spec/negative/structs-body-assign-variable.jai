#import "Basic";

counter := 3;

Point :: struct {
    x: int;
    x = counter;
}

main :: () {
    p: Point;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant declaration needs a constant value, but `counter` is a variable"
