// A procedure a macro declares cannot take a name the block used for something else.
#import "Basic";

size := 3;

declare_size :: () #expand {
    `size :: () -> int { return 1; }
}

main :: () {
    print("%\n", size);
    declare_size();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`size` already means the outer declaration in this block"
