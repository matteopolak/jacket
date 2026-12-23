// Ours: a key or value taken from the map itself survives the insert that rebuilds it
#import "Basic";
Map :: #import "Extensions/Hash_Map";

Big :: struct {
    words: [8] int;
}

// Scribbles over freed blocks, so reading one afterwards shows.
poisoning :: (mode: Allocator_Mode, size: s64, old_size: s64, old: *void, data: *void) -> *void {
    if mode == .FREE memset(old, 0xCD, old_size);
    return context.default_allocator.proc(mode, size, old_size, old, context.default_allocator.data);
}

main :: () {
    big: Big;
    for *big.words it.* = 7;

    values: Map.Map(int, Big);
    values.allocator = .{ poisoning, null };
    Map.insert(*values, 0, big);
    for 1..200 Map.insert(*values, it, Map.find(*values, it - 1).*);

    intact := 0;
    for 0..200 if Map.get(*values, it).words[7] == 7 intact += 1;

    print("insert value % %\n", values.count, intact);

    // Each key is the value stored by the insert before it, in the block about to be replaced.
    names: Map.Map(string, string);
    names.allocator = .{ poisoning, null };
    Map.insert(*names, "0", "1");
    for 1..100 Map.insert(*names, Map.find(*names, tprint("%", it - 1)).*, tprint("%", it + 1));

    chained := 0;
    for 0..100 if Map.contains(*names, tprint("%", it)) chained += 1;

    print("insert key %\n", chained);

    entries: Map.Map(string, string);
    entries.allocator = .{ poisoning, null };
    Map.insert(*entries, "0", "1");

    for 1..100 {
        value := Map.entry(*entries, Map.find(*entries, tprint("%", it - 1)).*);
        value.* = tprint("%", it + 1);
    }

    chained = 0;
    for 0..100 if Map.contains(*entries, tprint("%", it)) chained += 1;

    print("entry key %\n", chained);

    Map.free(*values);
    Map.free(*names);
    Map.free(*entries);
}

//= stdout
//| insert value 201 201
//| insert key 101
//| entry key 101
