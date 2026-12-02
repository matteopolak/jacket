// test: compile_fail("abs of an unsigned integer is the integer itself")
// With Math imported, an unsigned argument must not quietly become a float64 either.
#import "Math";
#import "Extensions/Linear";

main :: () {
    distance: u32 = 5;
    _ := abs(distance);
}
