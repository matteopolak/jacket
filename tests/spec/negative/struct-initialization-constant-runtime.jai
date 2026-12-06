#import "Basic";

Vec :: struct {
    x: float;
    y: float;
}

scale := 3;

CORNER :: Vec.{ cast(float) scale, 2 };

main :: () {
    print("%\n", CORNER.x);
}
