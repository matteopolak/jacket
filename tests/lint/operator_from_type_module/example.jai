#import "Basic";
Math :: #import "Math";

main :: () {
    u := Math.Vector2.{ 1, 2 };
    v := Math.Vector2.{ 3, 4 };

    print("%\n", u + v);
}
