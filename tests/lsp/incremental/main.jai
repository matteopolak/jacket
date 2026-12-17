// Ours: a program of several declarations that loads one file and imports a module beside it,
// for the incremental-equals-fresh checker.
#import "Basic";
#import "Geometry";
#load "loaded.jai";

Shape :: enum {
    CIRCLE;
    SQUARE;
    TRIANGLE;
}

Body :: struct {
    shape: Shape;
    size: int;
    name: string;
}

Stack :: struct(T: Type) {
    items: [..] T;
}

push :: (stack: *Stack($T), item: T) {
    array_add(*stack.items, item);
}

describe :: (body: Body) -> string {
    if body.shape == {
        case .CIRCLE; return "circle";
        case .SQUARE; return "square";
        case .TRIANGLE; return "triangle";
    }

    return "unknown";
}

total_area :: (bodies: [] Body) -> float {
    total := 0.0;
    for bodies total += area_of(it);
    return total;
}

largest :: (bodies: [] Body) -> Body {
    best: Body;

    for bodies {
        if it.size > best.size best = it;
    }

    return best;
}

scaled :: (body: Body, factor: int) -> Body {
    result := body;
    result.size *= factor;
    return result;
}

unused_example :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    bodies: [3] Body;
    bodies[0] = .{ shape = .CIRCLE, size = 2, name = "disc" };
    bodies[1] = .{ shape = .SQUARE, size = 3, name = "tile" };
    bodies[2] = scaled(bodies[1], 2);

    stack: Stack(int);

    push(*stack, 4);
    push(*stack, 5);

    count := 0;
    while count < bodies.count {
        print("%\n", describe(bodies[count]));
        count += 1;
    }

    print("%\n", total_area(bodies));
    print("%\n", largest(bodies).name);
    print("%\n", helper_sum(stack.items));
    print("%\n", perimeter(Point.{ 1, 2 }, Point.{ 4, 6 }));
}
