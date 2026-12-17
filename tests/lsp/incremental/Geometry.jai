// Ours: the module main.jai imports, for the incremental-equals-fresh checker.
Point :: struct {
    x: int;
    y: int;
}

distance_squared :: (a: Point, b: Point) -> int {
    dx := a.x - b.x;
    dy := a.y - b.y;
    return dx * dx + dy * dy;
}

perimeter :: (a: Point, b: Point) -> int {
    return 2 * (abs(a.x - b.x) + abs(a.y - b.y));
}

abs :: (v: int) -> int {
    if v < 0 return -v;
    return v;
}
