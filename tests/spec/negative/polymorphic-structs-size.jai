// A polymorphic struct has no size before its parameters are known.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

main :: () {
    n := size_of(Box);
}
