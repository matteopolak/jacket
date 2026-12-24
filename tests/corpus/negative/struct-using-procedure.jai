// `using` in a struct names a struct or an enum, not a procedure.
size :: () -> int {
    return 1;
}

Box :: struct {
    using size;
    width: int;
}

main :: () {
    box: Box;
    box.width = size();
}

// Ours: a procedure has no members for `using` to bring in.
