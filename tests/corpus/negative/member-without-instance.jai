// A member that is not a constant has a value only in an instance.
S :: struct {
    x: int;
}

main :: () {
    a := S.x;
}
