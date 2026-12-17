#import "Basic";

square :: (x: int) -> int {
    return x * x;
}

main :: () {
    p: *void = cast(*void) square;
    f := square;

    assert(f == p, "proc value equals its address");
    assert(p == f);
    assert(!(f != p));
    other: *void = null;

    assert(f != other);
}
// Cites: [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:13], [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:48:02]
