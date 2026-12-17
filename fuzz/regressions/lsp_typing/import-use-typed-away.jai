// test: compile_fail("only a 3x3 matrix of 4-byte elements can be PADDED")
#import "Extensions/Linear";

main :: () {
    m: Mat(4, float32, true);
}
