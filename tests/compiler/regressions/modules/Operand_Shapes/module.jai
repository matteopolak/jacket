// Types with operator overloads, for a module that never imports this one.
Vec2 :: struct {
    x: float32;
    y: float32;
}

operator + :: (a: Vec2, b: Vec2) -> Vec2 {
    return .{ a.x + b.x, a.y + b.y };
}

operator - :: (a: Vec2, b: Vec2) -> Vec2 {
    return .{ a.x - b.x, a.y - b.y };
}

operator - :: (a: Vec2) -> Vec2 {
    return .{ -a.x, -a.y };
}

operator * :: (a: Vec2, s: float32) -> Vec2 #symmetric {
    return .{ a.x * s, a.y * s };
}

operator == :: (a: Vec2, b: Vec2) -> bool {
    return a.x == b.x && a.y == b.y;
}

operator [] :: (v: Vec2, i: int) -> float32 {
    return ifx i == 0 then v.x else v.y;
}

Pair :: struct(T: Type) {
    first: T;
    second: T;
}

operator + :: (a: Pair($T), b: Pair(T)) -> Pair(T) {
    return .{ a.first + b.first, a.second + b.second };
}

operator == :: (a: Pair($T), b: Pair(T)) -> bool {
    return a.first == b.first && a.second == b.second;
}
