// A constant written in decimal is a number, not a bit pattern: naming it does not let it fill
// the sign bit of a smaller operand, so the operation widens as it does for the literal. Hex,
// binary and computed bit patterns still fill the operand's bits.
// Ours: jaic's rule for how a named constant converts.
#import "Basic";

WIDTH :: 220;
ALIAS :: WIDTH;
SUM :: 200 + WIDTH - 200;
BITS :: 0xdc;
SHIFTED :: 1 << 7;

Screen :: struct {
    WIDTH :: 220;
}

main :: () {
    x: s8 = 3;

    assert(x + WIDTH == 223);
    assert(WIDTH + x == 223);
    assert(x + ALIAS == 223);
    assert(x + SUM == 223);
    assert(x + Screen.WIDTH == 223);
    assert(x != WIDTH && x < WIDTH);

    LOCAL :: 220;
    COMPUTED :: 200 + 20;

    assert(x + LOCAL == 223);
    assert(x + COMPUTED == 223);

    assert(x + BITS == -33);
    assert(x + SHIFTED == -125);

    print("ok\n");
}
