// test: compile_fail("normalize needs float elements; IVec3 holds s32")
#import "Extensions/Linear";

main :: () {
    v := normalize(IVec3.{ 1, 2, 3 });
}
