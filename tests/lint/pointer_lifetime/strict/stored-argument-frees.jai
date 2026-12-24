// A value a callee stores in storage is not freed with that storage, however it gets there.
#import "Basic";

List :: struct {
    data: *string;
    count: int;
}

Item :: struct {
    name: string;
}

direct :: (list: *List, item: string) {
    list.data[list.count] = item;
    list.count += 1;
}

through_a_local :: (list: *List, item: string) {
    held := item;
    list.data[list.count] = held;
    list.count += 1;
}

through_two_locals :: (list: *List, item: string) {
    held := item;
    other := held;
    list.data[list.count] = other;
    list.count += 1;
}

through_a_member :: (list: *List, item: string) {
    held: Item;
    held.name = item;
    list.data[list.count] = held.name;
    list.count += 1;
}

use_direct :: () {
    list: List;
    list.data = alloc(100);
    name := copy_string("x");

    defer free(name);
    direct(*list, name);
    defer free(list.data);
}

use_local :: () {
    list: List;
    list.data = alloc(100);
    name := copy_string("x");

    defer free(name);
    through_a_local(*list, name);
    defer free(list.data);
}

use_two_locals :: () {
    list: List;
    list.data = alloc(100);
    name := copy_string("x");

    defer free(name);
    through_two_locals(*list, name);
    defer free(list.data);
}

use_member :: () {
    list: List;
    list.data = alloc(100);
    name := copy_string("x");

    defer free(name);
    through_a_member(*list, name);
    defer free(list.data);
}

release :: (text: string) {
    held := text;
    free(held);
}

freed_by_the_callee :: () {
    name := copy_string("x");
    release(name);
    free(name);
}

freed_through_a_copy :: () {
    name := copy_string("x");
    held := name;
    free(held);
    free(name);
}

main :: () {
    use_direct();
    use_local();
    use_two_locals();
    use_member();
    freed_by_the_callee();
    freed_through_a_copy();
}
