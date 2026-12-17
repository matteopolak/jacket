// A procedure a struct declares, reached through a `using` of a value of that struct, joins
// the overloads of the same name in outer scopes, as it does when reached through the struct.
#import "Basic";

Item :: struct {
    weight: int;
}

describe :: (owner: *Shelf, item: *Item) -> int {
    return item.weight * 10;
}

describe :: (owner: *Shelf, item: *$T, label: string) -> int {
    return label.count;
}

Shelf :: struct {
    count: int;

    describe :: (using shelf: *Shelf) -> int {
        item := Item.{ 3 };
        return count + describe(shelf, *item) + describe(shelf, *item, "four");
    }
}

main :: () {
    shelf := Shelf.{ count = 100 };

    assert(Shelf.describe(*shelf) == 134);

    {
        using shelf;
        item := Item.{ 5 };
        assert(describe(*shelf, *item) == 50);
        assert(describe(*shelf) == 134);
    }

    print("ok\n");
}
// Cites: [@episode-7-unions-2026-11-24-learning-jai-programming, 0:22:57], [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:52:14], [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:56:54]
