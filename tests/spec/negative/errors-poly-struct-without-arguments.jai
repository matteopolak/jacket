#import "Basic";

Box :: struct(T: Type) {
    value: T;
}

main :: () {
    b: Box;
    print("%\n", b.value);
}
