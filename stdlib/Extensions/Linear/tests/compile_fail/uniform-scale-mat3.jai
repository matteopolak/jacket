// test: compile_fail("scale with one number gives a Mat4 or an Affine")
#import "Extensions/Linear";

main :: () {
    m := scale(Mat3, 2.0);
}
