#import "Basic";

Moving_Storage :: struct {
    bytes: [4096] u8;
    used: s64;
    moves: s64;
}

moving_allocator :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    storage := cast(*Moving_Storage) allocator_data;

    if mode == .FREE return null;

    assert(mode == .ALLOCATE || mode == .RESIZE);
    offset := align_forward(storage.used, 16);

    assert(size >= 0 && offset + size <= storage.bytes.count);
    result := storage.bytes.data + offset;

    storage.used = offset + size;

    if old_memory {
        memcpy(result, old_memory, min(size, old_size));
        memset(old_memory, 0xdd, old_size);
        storage.moves += 1;
    }

    return result;
}

main :: () {
    storage: Moving_Storage;
    values: [..] s64;
    values.allocator = .{ moving_allocator, *storage };
    defer array_free(values);
    for index: 0..7 array_add(*values, index);

    before := values.data;

    array_add(*values, ..values);
    assert(values.data != before && storage.moves == 1);
    assert(values.count == 16);
    for index: 0..15 assert(values[index] == index % 8);

    suffix := array_view(values, 3, 6);

    array_add(*values, ..suffix);
    assert(values.count == 22 && storage.moves == 2);
    for index: 0..5 assert(values[16 + index] == (index + 3) % 8);

    array_add(*values, ..([] s64).{});
    assert(values.count == 22 && storage.moves == 2);
    array_copy(*values, array_view(values, 3, 6));
    assert(values.count == 6 && storage.moves == 2);
    for index: 0..5 assert(values[index] == (index + 3) % 8);

    array_copy(*values, values);
    assert(values.count == 6 && storage.moves == 2);
    elements_of_itself();
    print("ok\n");
}

// A string is passed by reference, so these items are read from the array's own storage.
elements_of_itself :: () {
    storage: Moving_Storage;
    names: [..] string;
    names.allocator = .{ moving_allocator, *storage };
    defer array_free(names);
    array_add(*names, "a", "b", "a", "c", "a");
    for 1..3 array_add(*names, "d");

    // The add that grows reads the item from the block it frees.
    assert(names.count == names.allocated);
    array_add(*names, names[1]);
    assert(storage.moves == 1 && names[8] == "b");

    // The shift overwrites the item's slot before the item is stored.
    array_insert_at(*names, names[3], 0);
    assert(names[0] == "c" && names[4] == "c");

    // Each removal moves the last element into a hole, here the item's own.
    removed := array_unordered_remove_by_value(*names, names[1]);

    assert(removed == 3 && names.count == 7);

    for names assert(it != "a");
}

// Cites: [@gmoshkin/dotfiles, jai/clipboard.jai:43], [@exercism/jai, exercises/shared/generator/canonical_data.jai:87]
//= stdout
//| ok
//= stderr
