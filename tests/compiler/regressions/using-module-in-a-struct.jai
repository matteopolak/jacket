// `using` of a module in a struct body brings its names into that body and adds no members.
#import "Basic";

Math :: #import "Math";

Circle :: struct {
    using Math;

    radius := sqrt(16.0);
    TURN :: 2 * PI;

    half_turn :: () -> float {
        return PI;
    }
}

main :: () {
    circle: Circle;
    print("% % %\n", circle.radius, Circle.TURN > 6, Circle.half_turn() > 3);
    print("%\n", size_of(Circle));
}

// test.stdout: "4 true true\n4\n"
// Ours: what jaic gives a `using` of a module in a struct body
