// A name with two overloads is not one procedure value.
pick :: (a: int) {}
pick :: (a: float) {}

main :: () {
    p := pick;
}
