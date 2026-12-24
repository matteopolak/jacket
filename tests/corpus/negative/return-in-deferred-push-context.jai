// A deferred statement cannot return, even from the block of a `push_context`.
f :: () -> int {
    {
        defer push_context context { return 5; }
    }
    return 1;
}

main :: () {
    f();
}
