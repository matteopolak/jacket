// A value without a name has no place after one with a name.
V :: struct {
    x, y, z: int;
}

main :: () {
    v := V.{x = 1, 2, 3};
}
