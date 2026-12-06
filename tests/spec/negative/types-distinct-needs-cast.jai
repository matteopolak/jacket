#import "Basic";

Handle :: #type,distinct u32;

main :: () {
    h: Handle = 1;
    b: u32 = 3;
    h = b;
}
