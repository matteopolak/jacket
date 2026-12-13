// `#dynamic_specialize` instantiates a polymorphic struct; a procedure is not one.
make :: (n: s64) -> s64 { return n; }

pick :: () -> Type #compile_time {
    return #dynamic_specialize make(n = 3);
}

main :: () {
    #run pick();
}
