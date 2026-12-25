// Ours: that a `#run` gives what the same procedure gives when the program runs it.
#import "Basic";

past_the_end :: () -> int {
    x := 42;
    p := *x + 1;

    p -= 1;

    return p.*;
}

main :: () {
    constant :: #run past_the_end();

    assert(constant == 42);
    assert(past_the_end() == 42);
}
