#import "Basic";

Plain :: struct { v: int; }

main :: () {
    a, b: Plain;
    if a == b print("same\n");
}
