#import "Basic";

// Adds one to the number it is given.

bump :: (n: int) -> int {
    return n + 1;
}

Pair :: struct {
    a: int;
    b: int;
}

/* Counts the pieces of a pair
   and returns them as one number. */

weight :: (p: Pair) -> int {
    return p.a + p.b;
}

// The directions a robot can turn.
// Left and right are relative to its heading.

Turn :: enum {
    LEFT;
    RIGHT;
}

#if true {
    // Doubles `n` and returns it.

    doubled :: (n: int) -> int {
        return n * 2;
    }
}

main :: () {
    print("%\n", doubled(2));
    print("%\n", bump(weight(.{ 1, 2 })));
}
