// test: compile_fail("`*` needs two values of one type, not Affine3A and Affine3; convert one with convert(Affine3A, value)")
#import "Extensions/Linear";

main :: () {
    a := Affine3A.IDENTITY;
    b := Affine3.IDENTITY;
    _ := a * b;
}
