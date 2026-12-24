Vec :: struct {
    x: int;
}

operator + :: (a: Vec, b: Vec) -> Vec {
    return .{ a.x + b.x };
}
// Ours: an operator a module exports
