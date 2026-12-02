// test: compile_fail("`*` needs two values of one type, not Mat3A and Mat3; convert one with convert(Mat3A, value)")
#import "Extensions/Linear";

main :: () {
    a := Mat3A.IDENTITY;
    b := Mat3.IDENTITY;
    _ := a * b;
}
