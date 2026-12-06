// A parameter that expects a type rejects any other argument.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

main :: () {
    b: Box(5);
}
