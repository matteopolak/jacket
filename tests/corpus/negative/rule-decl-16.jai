// A multi-value constant declaration cannot name more values than the expression has.
two :: () -> int, int { return 1, 2; }
A, B, C :: two();
main :: () {
    x := A + B + C;
}
