// test: compile_fail("swizzle letter 'z' in")
#import "Extensions/Linear";

main :: () {
    v := Vec2.{ 1, 2 };
    w := swizzle(v, "xz");
}
