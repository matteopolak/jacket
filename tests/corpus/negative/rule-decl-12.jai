// A nested procedure cannot read a runtime local of its enclosing procedure: it is not a closure.
main :: () {
    local := 5;
    inner :: () -> int { return local; }
    inner();
}
