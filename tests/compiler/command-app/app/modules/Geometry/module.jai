Point :: struct @serialize {
    x: int;
    y: int;
}

Shape_Kind :: enum {
    CIRCLE;
    SQUARE;
}

area :: (kind: Shape_Kind, size: int) -> int {
    if kind == .CIRCLE return 3 * size * size;

    return size * size;
}
