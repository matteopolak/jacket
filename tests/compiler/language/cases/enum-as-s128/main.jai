// Ours: An enum needs a cast to become an integer, 128-bit ones too.
E :: enum {
    A;
    B;
}

main :: () {
    x: s128 = E.B;
}
