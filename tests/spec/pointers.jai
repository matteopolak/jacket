// Conformance checks for docs/spec/types/pointers.md.
#import "Basic";

// Pointer types: the pointee need not be sized when the pointer is declared, so a struct can point to itself.
Node :: struct {
    next: *Node;
    value: int;
}

Entity :: struct {
    id: int;
    manager: *Manager;
}

Manager :: struct {
    entities: [3] Entity;
}

// Addresses and parameters: a pointer parameter lets the callee change the value it refers to.
bump :: (p: *int) {
    p.* += 1;
}

clamp_through :: (value_pointer: *int) {
    value := value_pointer.*;

    if value < 0 value = 0;

    value_pointer.* = value;
}

fill_array :: (a: *[3] int) {
    for 0..2 a.*[it] = it * 10;
}

// Implicit dereference: a struct passed by pointer reaches a parameter that takes the struct.
Pair :: struct {
    a, b: int;
}

sum_of :: (p: Pair) -> int {
    return p.a + p.b;
}

main :: () {
    // Pointer types.
    first, second: Node;

    first.next = *second;
    second.value = 4;
    assert(first.next.value == 4, "a struct can hold a pointer to its own type");
    manager: Manager;

    manager.entities[0].manager = *manager;
    assert(manager.entities[0].manager == *manager, "pointers to a type declared later");
    #assert size_of(*Node) == 8 && size_of(**int) == 8 && size_of(*void) == 8;

    // A void pointer takes any other pointer without a cast.
    n := 12;
    raw: *void = *n;
    back := cast(*int) raw;

    assert(back.* == 12, "round trip through *void");

    // Addresses and parameters.
    x := 1;

    bump(*x);
    assert(x == 2, "a pointer lets the callee change the value");
    neg := -5;

    clamp_through(*neg);
    assert(neg == 0, "read, adjust and store through the same pointer");
    grid: [3] int;

    fill_array(*grid);
    assert(grid[2] == 20, "a fixed array changed through a pointer");

    // Dereferencing: `.*` reads and stores.
    p := *x;

    p.* = 9;
    assert(x == 9 && p.* == 9, "store through a dereference");
    pp := *p;

    assert(pp.*.* == 9, "dereferencing twice");

    // Implicit dereference.
    pr := Pair.{ 3, 4 };
    ppr := *pr;

    assert(sum_of(ppr) == 7, "a pointer to a struct reaches a struct parameter");

    // Pointer arithmetic: whole elements, and the distance between two pointers.
    nums := int.[10, 20, 30, 40];
    cursor := *nums[0];

    cursor += 1;
    assert(cursor.* == 20, "+= moves one element");
    last := *nums[3];

    assert(last - cursor == 2, "the distance counts elements");
    view: [] int = nums;
    data := view.data;

    data += 2;
    assert(data.* == 30, "+= on .data");

    // Constant pointers: adding or subtracting a count, or casting, keeps a pointer known at compile time.
    BASE :: cast(*int) 0x1000;
    NEXT :: BASE + 2;
    PREV :: NEXT - 1;
    BYTES :: cast(*u8) NEXT;

    #assert NEXT == cast(*int) 0x1010;
    #assert PREV == cast(*int) 0x1008;
    #assert BYTES == cast(*u8) 0x1010;

    // An integer and a pointer add in either order, scaled by the pointee's size.
    #assert 2 + BASE == BASE + 2;
    numbers := int.[10, 20, 30];
    low := numbers.data;

    assert(1 + low == low + 1 && (1 + low).* == 20, "integer + pointer at run time");

    #run {
        values := int.[10, 20, 30];
        assert(2 + values.data == values.data + 2, "integer + pointer at compile time");
    };

    // Relative pointers.
    // not yet: the `*~` relative pointer type is not part of the language, so its offset, range and
    // null rules cannot be checked.

    // Ownership.
    // not yet: the `*!` ownership mark is not part of the language.

    print("ok\n");
}
