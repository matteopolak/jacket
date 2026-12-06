#import "Basic";

Left :: struct { v: int; }
Right :: struct { v: int; }

main :: () {
    l: Left;
    r: Right = l;
}
