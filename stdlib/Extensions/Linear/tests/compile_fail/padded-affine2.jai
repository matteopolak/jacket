// test: compile_fail("only a 3D affine transform of 4-byte elements can be PADDED")
#import "Extensions/Linear";

main :: () {
    a: Affine(2, float32, true);
}
