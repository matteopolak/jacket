// test: compile_fail("not Vec3 and IVec3; convert one with convert(Vec3, value)")
#import "Extensions/Linear";

main :: () {
    a := Vec3.{ 1, 2, 3 };
    b := IVec3.{ 1, 2, 3 };
    c := a + b;
}
