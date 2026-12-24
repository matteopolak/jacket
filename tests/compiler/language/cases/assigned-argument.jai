// Ours: that jaic refuses to write an argument however the write is spelled.
S :: struct {
    a: s64;
}

two :: () -> S, int {
    return .{ 7 }, 2;
}

f :: (s: S) {
    s =, y := two();
}

main :: () {}
