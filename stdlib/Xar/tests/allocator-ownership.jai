#import "Basic";
#import "Xar";
X :: #import "Xar";

Owner :: struct {
    base: Allocator;
    allocations: s64;
    frees: s64;
}

allocate :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    owner := cast(*Owner) allocator_data;
    result := owner.base.proc(mode, requested_size, old_size, old_memory, owner.base.data);

    if mode == .ALLOCATE && result owner.allocations += 1;
    if mode == .FREE && old_memory owner.frees += 1;

    return result;
}

compare :: (a: s64, b: s64) -> s64 {
    if a < b return -1;
    if a > b return 1;
    return 0;
}

main :: () {
    #assert !#exists(X.location);
    #assert !#exists(X.element_pointer);
    #assert !#exists(X.sort_in_place);
    #assert !#exists(X.xar_get);
    if type_info(X.Xar(s64, 2, 4)).name != "Xar" exit(2);

    owner := Owner.{ base = context.allocator };
    other := Owner.{ base = context.allocator };
    saved := context.allocator;

    context.allocator = .{ allocate, *owner };
    array: X.Xar(s64, 2, 4);
    pointers: [32] *s64;

    for value: 0..31 {
        pointer := X.xar_add(*array, value);
        if !pointer || pointer.* != value exit(3);
        pointers[value] = pointer;
        for previous: 0..value if pointers[previous].* != previous exit(4);
    }

    context.allocator = .{ allocate, *other };
    if array.count != 32 || owner.allocations != 4 || other.allocations != 0 exit(5);
    for *value, index: array if value != pointers[index] exit(6);

    visited: s64;

    for value, index: array {
        if value != index || index != visited exit(13);
        visited += 1;
    }

    if visited != 32 exit(14);
    for *value: array value.* += 1;
    for value, index: array if value != index + 1 exit(15);

    if owner.allocations != 4 || array.count != 32 exit(17);

    for *value, index: array value.* = (index * 7) % 32;

    X.quick_sort(array, compare);
    for value, index: array if value != index exit(18);

    X.xar_reset(*array);
    if array.count != 0 || owner.frees != 4 || other.frees != 0 exit(19);
    for chunk: array.chunks if chunk != null exit(20);
    if array.allocator.proc != allocate || array.allocator.data != *owner exit(21);

    pointer := X.xar_add(*array, 77);
    if !pointer || pointer.* != 77 || owner.allocations != 5 || other.allocations != 0 exit(22);

    X.xar_reset(*array);
    context.allocator = saved;
    if owner.frees != 5 exit(23);

    write_string("ok\n");
}

// Cites: [@fda0/treasure, src/modules/tr_box_layout.jai:670], [@tackwin/iceescape, src/Instance.jai:193], [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 1:53:53]
//= stdout
//| ok
