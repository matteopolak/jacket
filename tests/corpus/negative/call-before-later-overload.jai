// The call would change meaning with the overload below it.
main :: () {
    f :: (x: float) {}
    f(1);
    f :: (x: int) {}
}
