Shape :: struct {
    kind: enum {
        CIRCLE;
        SQUARE;
    };
    size: float;
}

area :: (shape: Shape) -> float {
    if shape.kind == .CIRCLE return PI * squared(shape.size);
    return squared(shape.size);
}

#scope_file

PI :: 3.14159;

squared :: (x: float) -> float {
    return x * x;
}
