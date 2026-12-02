// test: compile_fail("has no member `z`")
#import "Extensions/Linear";

main :: () {
    v := Vec2.{ 1, 2 };
    v.z = 3;
}
