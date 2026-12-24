// Ours: a name the enum does not have was asked for and ignored.
E :: enum {
    A;
    B;
}

F :: enum {
    using,only(Nope) E;
    D;
}

main :: () {
    x := F.D;
}
