// A by-value `for` variable is a copy of the element, so growing the array inside the loop cannot
// change it; `for *` still points at the element.
#import "Basic";

Item :: struct {
    x, y: s8;
    steps: s16;
}

main :: () {
    queue: [..] Item;

    array_add(*queue, .{ 3, 6, 0 });
    changed := 0;

    for c: queue {
        array_add(*queue, .{ c.x, c.y, c.steps + 1 });
        array_add(*queue, .{ c.x, c.y, c.steps + 1 });
        array_add(*queue, .{ c.x, c.y, c.steps + 1 });

        if c.x != 3 || c.y != 6 changed += 1;
        if queue.count > 2000 break;
    }

    assert(changed == 0);

    first: [2] Item;
    for *item: first item.x = 9;

    assert(first[0].x == 9);
}
