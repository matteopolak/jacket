// Ours: an `xx` operand next to a literal or an untyped constant, with no type wanted by the context, casts to the type
// the constant has by default.
// jailint: allow-file(lossy_xx)
#import "Basic";

GRID_WIDTH :: 20;

wrap :: x => xx (x + GRID_WIDTH) % GRID_WIDTH;

main :: () {
    value: float32 = 21.5;
    wrapped := xx (value + GRID_WIDTH) % GRID_WIDTH;

    assert(wrapped == 1);
    assert(type_of(wrapped) == s64);

    assert(wrap(value) == 1);
    print("ok\n");
}
