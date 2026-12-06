// Assignment cannot be overloaded.
Box :: struct { v: int; }

operator = :: (a: *Box, b: Box) {
    a.v = b.v;
}

main :: () {
    a: Box;
    b: Box;
    a = b;
}
