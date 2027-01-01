// Cites: [@anna-cherno/raylib-platformer, source/draw.jai:43]
// `atan2` of two integers under `xx` is the `float32` one, whose result a `float32` rotation takes.
#import "Basic";
#import "Math";

main :: () {
    x: s32 = 1;
    y: s32 = 2;
    angle := atan2(xx x, xx -y);

    assert(type_of(angle) == float32);
    print("ok\n");
}
