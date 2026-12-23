// Each run of a loop selects its element again, so freeing it says nothing of the next one.
#import "Basic";

Named :: struct {
    name: *u8;
}

each_element :: (items: [] *u8) {
    for items free(it);
}

named_element :: (items: [] *u8) {
    for item: items free(item);
}

field_of_element :: (things: [] Named) {
    for things free(it.name);
}

field_of_local_elements :: () {
    things: [2] Named;
    things[0].name = alloc(1);
    things[1].name = alloc(1);
    for things free(it.name);
}

indexed :: (items: [] *u8) {
    for i: 0..items.count - 1 free(items[i]);
}

indexed_copy :: (items: [] *u8) {
    for i: 0..items.count - 1 {
        item := items[i];
        free(item);
    }
}

counted :: (items: [] *u8) {
    i := 0;

    while i < items.count {
        free(items[i]);
        i += 1;
    }
}

nested :: (lists: [][..] *u8) {
    for list: lists {
        for list free(it);
    }
}

moved_subscript :: (items: [] *u8) {
    i := 0;

    while i < items.count {
        k := i;
        free(items[k]);
        free(items[i + 1]);
        i += 2;
    }
}

rewritten_subscript :: (items: [] *u8, first: int, second: int) {
    k := first;
    free(items[k]);
    k = second;
    free(items[k]);
}

refilled_every_run :: (again: bool) {
    blocks: [8] *u8;

    while again {
        for 0..7 blocks[it] = New(u8);
        for 0..7 free(blocks[it]);
    }
}

bad_twice_in_one_run :: (items: [] *u8) {
    for items {
        free(it);
        free(it);
    }
}

bad_same_pointer_every_run :: (p: *u8) {
    for 0..3 free(p);
}

bad_kept_from_an_earlier_run :: (items: [] *u8) {
    previous: *u8;

    for items {
        if previous print("%\n", previous.*);

        free(it);
        previous = it;
    }
}

bad_copy_and_element :: (items: [] *u8, k: int, again: bool) {
    while again {
        item := items[k];
        free(item);
        free(items[k]);
    }
}

bad_same_subscript_every_run :: (items: [] *u8, k: int) {
    for 0..3 free(items[k]);
}

bad_twice_under_a_moving_subscript :: (items: [] *u8) {
    for i: 0..items.count - 1 {
        item := items[i];
        free(item);
        free(items[i]);
    }
}

bad_element_twice :: (items: [] *u8, k: int) {
    free(items[k]);
    free(items[k]);
}

main :: () {
    each_element(.[]);
    named_element(.[]);
    field_of_element(.[]);
    indexed(.[]);
    indexed_copy(.[]);
    counted(.[]);
    nested(.[]);
    moved_subscript(.[]);
    rewritten_subscript(.[], 0, 1);
    refilled_every_run(true);
    bad_twice_in_one_run(.[]);
    bad_copy_and_element(.[], 0, true);
    bad_same_subscript_every_run(.[], 0);
    bad_twice_under_a_moving_subscript(.[]);
    bad_element_twice(.[], 0);
    bad_same_pointer_every_run(null);
    bad_kept_from_an_earlier_run(.[]);
}
