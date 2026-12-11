// A literal whose address is taken inside a procedure lives in that call's frame, like a local.
Pair :: struct {
    a: int;
    b: int;
}

named_local :: () -> *Pair {
    pair: Pair;
    return *pair;
}

bare_literal :: () -> *Pair {
    return *Pair.{ 1, 2 };
}

parenthesized_literal :: () -> *Pair {
    return *(Pair.{ 3, 4 });
}

read_through_literal :: () -> int {
    p := *Pair.{ 5, 6 };
    return p.a + p.b;
}

main :: () {
    a := named_local();
    b := bare_literal();
    c := parenthesized_literal();
    d := read_through_literal();
}
