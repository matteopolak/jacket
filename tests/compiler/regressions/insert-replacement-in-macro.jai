// A `#insert` replacement is part of the macro that writes it: its `return` leaves the macro,
// a backtick in it reaches the macro's caller, and `remove` can stand as a replacement.
// Ours: a replacement behaves as the same statement in the macro's body does.
#import "Basic";

List :: struct {
    items: [..] int;
    after_loop: int;
}

for_expansion :: (l: *List, body: Code, flags: For_Flags) #expand {
    i := 0;

    while i < l.items.count {
        defer i += 1;

        `it := l.items[i];
        `it_index := i;

        #insert(remove = {
            array_ordered_remove_by_index(*l.items, `it_index);
            i -= 1;
        }) body;
    }
}

Wrapped :: struct {
    list: List;
}

for_expansion :: (w: *Wrapped, body: Code, flags: For_Flags) #expand {
    for w.list {
        `it := it;
        `it_index := it_index;

        #insert(remove = remove) body;
    }
}

Stop :: struct {}

for_expansion :: (s: *Stop, body: Code, flags: For_Flags) #expand {
    for i: 0..3 {
        `it := i;
        `it_index := i;

        #insert(break = {
            return;
        }) body;
    }

    assert(false, "`return` in the replacement leaves the macro, skipping this");
}

stop_at_two :: () -> int {
    s: Stop;
    seen := 0;

    for s {
        if it == 2 break;
        seen += 1;
    }

    return seen + 10;
}

main :: () {
    list: List;

    for 1..6 array_add(*list.items, it);
    for list if it % 2 == 0 remove;

    assert(list.items.count == 3 && list.items[0] == 1 && list.items[1] == 3 && list.items[2] == 5);

    wrapped: Wrapped;

    for 1..4 array_add(*wrapped.list.items, it);
    for wrapped if it == 2 remove;

    assert(wrapped.list.items.count == 3 && wrapped.list.items[1] == 3);
    assert(stop_at_two() == 12);
    print("ok\n");
}
