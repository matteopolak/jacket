// A parameter is read-only inside the procedure, including a struct passed by value.
#import "Basic";

Big :: struct {
    a, b, c, d: int;
}

change :: (b: Big) -> int {
    b.a = 99;
    return b.a;
}

main :: () {
    print("%\n", change(.{ 1, 2, 3, 4 }));
}
