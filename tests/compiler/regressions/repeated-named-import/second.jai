Basic :: #import "Basic";

WANTED :: 2 + 2;

Shapes :: #import,dir "shapes"(SIDES = WANTED);

second :: () {
    Basic.print("%\n", Shapes.SIDES + 2);
}
// Ours: names the same instance with its parameter spelled another way
