// Cites: [@anna-cherno/raylib-platformer, source/draw.jai:43]
// An `xx` argument fits every overload of a procedure equally, so the first one declared takes it: `atan2` of two
// autocast arguments is the `float32` one, which the result of a game's float32 angle needs.
#import "Basic";
#import "Math";

main :: () {
    x: float32 = 1;
    y: float32 = 2;
    angle := atan2(xx x, xx -y);

    assert(type_of(angle) == float32);
    print("ok\n");
}
