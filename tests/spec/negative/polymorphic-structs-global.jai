// Global data cannot hold a polymorphic struct.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

p: Box;

main :: () {}
