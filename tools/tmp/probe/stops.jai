#import "Basic";

main :: () {
    x := 1;
    debug_break();
    assert(x == 2, "x is %", x);
}
