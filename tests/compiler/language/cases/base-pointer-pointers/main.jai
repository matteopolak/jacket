// Ours: a pointer to the head of a larger allocation once cut off all the rest.
#import "Basic";

Entity :: struct {
    kind: int;
}

Player :: struct {
    using #as base: Entity;
    name: *string;
}

make :: () -> *Entity {
    player := New(Player);
    player.name = New(string);
    return player;
}

E :: #run make();

main :: () {
    print("%\n", E.kind);
}
