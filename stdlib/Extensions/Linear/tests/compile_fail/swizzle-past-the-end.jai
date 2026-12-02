// test: compile_fail("swizzle letter 'z' in \"xz\" is past the end of Vec2")
#import "Extensions/Linear";

main :: () {
    v := Vec2.{ 1, 2 };
    w := swizzle(v, "xz");
}
