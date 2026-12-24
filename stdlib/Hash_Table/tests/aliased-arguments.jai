// Ours: a key or value taken from the table itself survives the add that grows it
#import "Basic";
#import "Hash_Table";

Big :: struct {
    words: [8] int;
}

// Scribbles over freed blocks, so reading one afterwards shows.
poisoning :: (mode: Allocator_Mode, size: s64, old_size: s64, old: *void, data: *void) -> *void {
    if mode == .FREE memset(old, 0xCD, old_size);
    return context.default_allocator.proc(mode, size, old_size, old, context.default_allocator.data);
}

intact :: (table: *Table(int, Big)) -> bool {
    for table for word: it.words if word != 7 return false;
    return true;
}

main :: () {
    big: Big;
    for *big.words it.* = 7;

    added: Table(int, Big);
    added.allocator = .{ poisoning, null };
    table_add(*added, 0, big);
    for 1..200 table_add(*added, it, table_find_pointer(*added, it - 1).*);

    print("add % %\n", added.count, intact(*added));

    set: Table(int, Big);
    set.allocator = .{ poisoning, null };
    table_set(*set, 0, big);
    for 1..200 table_set(*set, it, table_find_pointer(*set, it - 1).*);

    print("set % %\n", set.count, intact(*set));

    // Each key is the value stored by the add before it, in the block about to be replaced.
    names: Table(string, string);
    names.allocator = .{ poisoning, null };
    table_add(*names, "0", "1");

    for 1..100 {
        previous := table_find_pointer(*names, tprint("%", it - 1));
        table_add(*names, previous.*, tprint("%", it + 1));
    }

    chained := 0;
    for 0..100 if table_find_pointer(*names, tprint("%", it)) chained += 1;

    print("add key %\n", chained);

    found: Table(string, string);
    found.allocator = .{ poisoning, null };
    find_or_add(*found, "0").* = "1";

    for 1..100 {
        previous := table_find_pointer(*found, tprint("%", it - 1));
        value := find_or_add(*found, previous.*);
        value.* = tprint("%", it + 1);
    }

    chained = 0;
    for 0..100 if table_find_pointer(*found, tprint("%", it)) chained += 1;

    print("find_or_add key %\n", chained);

    deinit(*added);
    deinit(*set);
    deinit(*names);
    deinit(*found);
}

//= stdout
//| add 201 true
//| set 201 true
//| add key 101
//| find_or_add key 101
