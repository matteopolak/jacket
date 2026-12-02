// test: compile_fail("`%` needs integer elements; Vec3 holds float32")
#import "Extensions/Linear";

main :: () {
    v := Vec3.{ 5, 6, 7 } % 3;
}
