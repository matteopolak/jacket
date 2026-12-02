// Generic procedures and macros that apply operators to their operands' types without importing
// the modules that declare those types.
lerp :: (a: $T, b: T, t: float32) -> T {
    return a + (b - a) * t;
}

scaled_first :: (s: float32, v: $T) -> T {
    return s * v;
}

sum_of :: (a: $T, b: T) -> T {
    return a + b;
}

negated :: (a: $T) -> T {
    return -a;
}

total :: (items: [] $T) -> T {
    sum: T;
    for items sum += it;
    return sum;
}

same :: (a: $T, b: T) -> bool {
    return a == b;
}

differ :: (a: $T, b: T) -> bool {
    return a != b;
}

second :: (v: $T) -> float32 {
    return v[1];
}

doubled :: (a: $T) -> T #expand {
    return a + a;
}

// The body is checked in this module's scope, where neither operand type is declared.
combine :: (a: $T, b: T, body: Code) -> T #expand {
    left := a;
    right := b;
    return #insert,scope() body;
}
