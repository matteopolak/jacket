// A constant of a module that the context names is a constant: reaching it reads no variable.
// Ours: naming a constant member through a variable needs only the variable's type.
#import "Basic";

Numbers :: #import "Math";

#add_context numbers :: Numbers;

HALF_TURN :: context.numbers.PI;
half_turn := context.numbers.PI;

main :: () {
    assert(HALF_TURN == Numbers.PI);
    assert(half_turn == Numbers.PI);
    print("ok\n");
}
