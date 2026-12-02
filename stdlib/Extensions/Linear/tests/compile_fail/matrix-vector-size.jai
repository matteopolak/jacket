// test: compile_fail("a Mat3 multiplies a 3-element vector of float32, not Vec4")
#import "Extensions/Linear";

main :: () {
    v := Mat3.IDENTITY * Vec4.{ 1, 2, 3, 4 };
}
