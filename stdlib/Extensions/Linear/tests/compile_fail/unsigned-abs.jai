// test: compile_fail("abs of an unsigned integer is the integer itself")
#import "Extensions/Linear";

main :: () {
    distance: u32 = 5;
    _ := abs(distance);
}
