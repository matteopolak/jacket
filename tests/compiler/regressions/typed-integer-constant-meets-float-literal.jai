// A typed integer constant combined with an untyped float constant is a float32 where the context
// asks for one, as a variable declared from the result is.
#import "Basic";

Box :: struct {
    x, y, w, h: float32;
}

WIDTH: s32 : 800;
HEIGHT :: 450;

blend :: (a: float32, b: float32) -> float32 {
    return a + b;
}

blend :: (a: float64, b: float64) -> float64 {
    return a + b;
}

main :: () {
    box: Box = .{ WIDTH / 2.0 - 100, 180, 225, HEIGHT - 20.0 };

    assert(box.x == 300);
    assert(box.w == 225);
    assert(box.h == 430);

    box.y = WIDTH - 130.0 - box.h;

    assert(box.y == 240);

    inferred := WIDTH * 0.5;

    assert(type_of(inferred) == float32);
    assert(inferred == 400);

    wide: float64 = WIDTH / 3.0;

    assert(wide > 266.66 && wide < 266.67);

    // An integer variable meeting a float constant, passed where overloads take float32 or
    // float64, is a float32 as a literal is.
    count: int = 3;
    sum := blend(1.5, count * 0.5);

    assert(type_of(sum) == float32);
    assert(sum == 3);

    // An integer constant minus a product with a float constant, as a float32 member.
    width: s32 = 2;
    edge: Box;

    edge = .{ WIDTH - width * 4.0 - 20, 0, 0, 0 };

    assert(edge.x == 772);

    print("ok\n");
}
