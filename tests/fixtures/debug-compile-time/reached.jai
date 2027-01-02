// Ours: names a compile-time debugger finds through `using` locals and parameters, and `context`.
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

Door :: struct {
    id: int;
}

sum :: (using door: Door, at: *Point) -> int {
    using at;
    using offset := Point.{30, 40};
    total := id + offset.x;
    return total;
}

shadowed :: (using door: Door) -> int {
    id := 99;
    return id;
}

main :: () {}

#run {
    place := Point.{3, 4};
    print("% %\n", sum(.{7}, *place), shadowed(.{1}));
};
