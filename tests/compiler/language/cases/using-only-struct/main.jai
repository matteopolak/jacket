// Ours: a name the struct does not have was asked for and ignored.
S :: struct {
    x: int;
}

main :: () {
    s: S;
    using,only(Nope) s;
}
