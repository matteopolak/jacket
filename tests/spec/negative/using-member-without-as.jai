// A `using` member only brings its names in: without `#as` the struct does not convert to it.
Entity :: struct {
    id: int;
}

Player :: struct {
    using entity: Entity;
}

take :: (e: *Entity) {
}

main :: () {
    p: Player;
    p.id = 3;
    take(*p);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "argument of type `*Player` does not match parameter type `*Entity`"
