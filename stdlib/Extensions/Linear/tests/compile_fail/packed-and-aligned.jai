// test: compile_fail("not Vec3 and Vec3A")
#import "Extensions/Linear";

main :: () {
    a := Vec3.{ 1, 2, 3 };
    b := Vec3A.{ 1, 2, 3 };
    same := a == b;
}
