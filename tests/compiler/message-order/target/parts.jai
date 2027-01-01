Item :: struct {
    kind: Kind;
    count: int;
    next: *Item;
}

Kind :: enum {
    PLAIN;
    FANCY;
}

twice :: (x: $T) -> T {
    return x + x;
}

bump :: (x: int) -> int #expand {
    return x + 1;
}

BUMPED :: #run bumped_constant();

bumped_constant :: () -> int {
    return bump(41);
}
