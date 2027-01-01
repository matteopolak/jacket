#import "Basic";

Point :: struct {
    x, y: int;
}

sum :: (xs: [] int) -> int {
    total: int = ---;
    for xs total += it;
    return total;
}

first :: () -> u8 {
    buffer: [64] u8 = ---;
    return buffer[0];
}

corner :: () -> int {
    p: Point = ---;
    print("%\n", p.x);
    return 0;
}

// The value is worked out before `x` is written.
counts_from_garbage :: () -> int {
    x: int = ---;
    x = x + 1;
    return x;
}

main :: () {
    print("%\n", sum(.[1, 2]));
    print("%\n", first());
    print("%\n", corner());
    print("%\n", counts_from_garbage());
}
