// An opt-in hash map that probes sixteen slots at a time.
//
// ```jai
// Map :: #import "Extensions/Hash_Map";
// using,only(for_expansion) Map;
//
// ages: Map.Map(string, int);
// defer Map.free(*ages);
//
// Map.insert(*ages, "ada", 36);
// age := Map.get(*ages, "ada");
// for value, name: ages print("% is %\n", name, value);
// ```
//
// Iteration order is whatever the layout gives, and changes whenever the map grows.

// Compare the sixteen control bytes of a group with the vector unit. Set it to true to use plain
// loops instead (wasm targets always do), which gives the same answers.
#module_parameters(SCALAR_GROUPS := false);

// A hash map from `Key` to `Value`. Integers, enums, bools, pointers, strings and floats work as keys out of the box
// (a struct of integers, enums and bools with no padding is hashed as its bytes, and needs an `equal`); pass `hash` and `equal` for anything else. `hash` is a `(Key) -> u64` that mixes
// well at both ends: the low bits pick the slot and the top seven bits are the tag. `fx_hash`, `xxh64`, `fnv1a` and
// `meow` of `Extensions/Digest` fit directly. The zero value is an empty map that allocates on the first insert; free it
// with [free].
//
// A custom key and a named hash:
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
// Digest :: #import "Extensions/Digest";
//
// Point :: struct {
//     x, y: s32;
// }
// point_hash :: (p: Point) -> u64 {
//     return Digest.combine(Digest.fx_hash(p.x), Digest.fx_hash(p.y));
// }
// point_equal :: (a: Point, b: Point) -> bool {
//     return a.x == b.x && a.y == b.y;
// }
// points: Hash_Map.Map(Point, string, hash = point_hash, equal = point_equal);
// defer Hash_Map.free(*points);
//
// Hash_Map.insert(*points, .{ 1, 2 }, "a");
// assert(Hash_Map.get(*points, .{ 1, 2 }) == "a");
//
// by_name: Hash_Map.Map(string, int, hash = Digest.fnv1a);
// defer Hash_Map.free(*by_name);
// Hash_Map.insert(*by_name, "x", 1);
// assert(Hash_Map.get(*by_name, "x") == 1);
// ```
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
// using,only(for_expansion) Hash_Map;
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, "one", 1);
// assert(map.count == 1 && Hash_Map.get(*map, "one") == 1);
// ```
Map :: struct(Key: Type, Value: Type, hash: (Key) -> u64 = null, equal: (Key, Key) -> bool = null) {
    // Entries in the map. Read only.
    count: int;
    // Slots in the map: zero before the first insert, then a power of two, at least GROUP_SIZE.
    // Read only.
    capacity: int;

    // The fields below are internal: do not read or write them.

    // Empty slots that may still be filled before the map has to be rebuilt.
    growth_left: int;
    allocator: Allocator;
    // One byte per slot, followed in the same allocation by the entries.
    control: *u8;
    entries: *Entry;

    Entry :: struct {
        key: Key;
        value: Value;
    }

    #if hash {
        hash_function :: hash;
    } else {
        hash_function :: (key: Key) -> u64 {
            return default_hash(key);
        }
    }
    #if equal {
        equal_function :: equal;
    } else {
        equal_function :: (a: Key, b: Key) -> bool {
            return a == b;
        }
    }
}

// Stores the value under the key. Returns the value it replaced (zero if there was none) and
// whether there was one.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// _, replaced := Hash_Map.insert(*map, "a", 1);
// assert(!replaced);
// previous, replaced2 := Hash_Map.insert(*map, "a", 2);
// assert(replaced2 && previous == 1);
// ```
insert :: (map: *Map, key: map.Key, value: map.Value) -> (previous: map.Value, replaced: bool) {
    if map.capacity == 0 rebuild(map, GROUP_SIZE);

    start, tag := split_hash(map, key);
    free_slot: s64;
    found := locate(map, key, start, tag, *free_slot);

    previous: map.Value;

    if found >= 0 {
        item := map.entries + found;
        previous = item.value;
        item.value = value;
        return previous, true;
    }

    claim(map, key, value, start, tag, free_slot);

    return previous, false;
}

// A pointer to the key's value, or null if it is missing. The pointer stays valid until the map
// is next rebuilt by an insert or entry.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, "hits", 1);
// hits := Hash_Map.find(*map, "hits");
// hits.* += 1;
// assert(Hash_Map.get(*map, "hits") == 2);
// assert(Hash_Map.find(*map, "misses") == null);
// ```
find :: (map: *Map, key: map.Key) -> *map.Value {
    slot := find_slot(map, key);
    if slot < 0 return null;
    return *(map.entries + slot).value;
}

// A copy of the key's value, or `default` if it is missing.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, "a", 1);
// assert(Hash_Map.get(*map, "a") == 1);
// assert(Hash_Map.get(*map, "b", -1) == -1);
// ```
get :: (map: *Map, key: map.Key, default: map.Value = .{}) -> map.Value {
    slot := find_slot(map, key);
    if slot < 0 return default;
    return (map.entries + slot).value;
}

// A pointer to the key's value, adding a zero-initialized one if the key is missing. `added`
// says whether it was added. Handy for counting.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// counts: Hash_Map.Map(string, int);
// defer Hash_Map.free(*counts);
//
// for word: string.["a", "b", "a"] {
//     count := Hash_Map.entry(*counts, word);
//     count.* += 1;
// }
// assert(Hash_Map.get(*counts, "a") == 2);
// ```
entry :: (map: *Map, key: map.Key) -> (value: *map.Value, added: bool) {
    if map.capacity == 0 rebuild(map, GROUP_SIZE);

    start, tag := split_hash(map, key);
    free_slot: s64;
    found := locate(map, key, start, tag, *free_slot);

    if found >= 0 return *(map.entries + found).value, false;

    zero: map.Value;

    return claim(map, key, zero, start, tag, free_slot), true;
}

// Removes the key. Returns its value (zero if it was missing) and whether it was there.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, "a", 1);
// value, removed := Hash_Map.delete(*map, "a");
// assert(removed && value == 1 && map.count == 0);
// ```
delete :: (map: *Map, key: map.Key) -> (value: map.Value, removed: bool) {
    value: map.Value;

    slot := find_slot(map, key);

    if slot < 0 return value, false;

    value = (map.entries + slot).value;
    remove_slot(map, slot);

    return value, true;
}

// Whether the key is in the map.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(string, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, "a", 1);
// assert(Hash_Map.contains(*map, "a") && !Hash_Map.contains(*map, "b"));
// ```
contains :: (map: *Map, key: map.Key) -> bool {
    return find_slot(map, key) >= 0;
}

// Room for `expected_count` entries in total, so inserting up to that many never rebuilds the map.
// A count too large for any map to hold fails an assert.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(int, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.reserve(*map, 1000);
// capacity := map.capacity;
// for 0..999 Hash_Map.insert(*map, it, it);
// assert(map.capacity == capacity);
// ```
reserve :: (map: *Map, expected_count: s64) {
    assert(expected_count >= 0);

    wanted := max(expected_count, map.count);
    capacity: s64 = GROUP_SIZE;

    while max_load(capacity) < wanted {
        // Doubling past this would wrap around.
        assert(capacity <= 0x3FFF_FFFF_FFFF_FFFF, TOO_LARGE);
        capacity *= 2;
    }

    if capacity > map.capacity {
        old, old_size := rebuild(map, capacity);
        free_block(map, old, old_size);
    }
}

// Removes every entry and keeps the memory.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(int, int);
// defer Hash_Map.free(*map);
//
// Hash_Map.insert(*map, 1, 1);
// Hash_Map.clear(*map);
// assert(map.count == 0 && map.capacity > 0);
// ```
clear :: (map: *Map) {
    if map.capacity == 0 return;

    memset(map.control, EMPTY, map.capacity);
    map.count = 0;
    map.growth_left = max_load(map.capacity);
}

// Removes every entry and frees the memory. The map can be used again afterwards.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
//
// map: Hash_Map.Map(int, int);
// Hash_Map.insert(*map, 1, 1);
// Hash_Map.free(*map);
// assert(map.count == 0 && map.capacity == 0);
// ```
free :: (map: *Map) {
    if map.control map.allocator.proc(.FREE, 0, block_size(map), map.control, map.allocator.data);

    map.control = null;
    map.entries = null;
    map.count = 0;
    map.capacity = 0;
    map.growth_left = 0;
}

// `for value, key: map {...}` visits every entry: `it` is the value (a pointer to it under
// `for *`), `it_index` the key. `remove it` takes the current entry out, and a second one for the
// same entry is an assertion failure. Anything else that
// changes the map inside the loop, adding included, invalidates the loop.
//
// ```jai
// Hash_Map :: #import "Extensions/Hash_Map";
// using,only(for_expansion) Hash_Map;
//
// map: Hash_Map.Map(int, int);
// defer Hash_Map.free(*map);
//
// for 1..5 Hash_Map.insert(*map, it, it * 10);
// for value, key: map if key % 2 == 0 remove value;
// total := 0;
// for value: map total += value;
// assert(total == 90);
// ```
for_expansion :: (map: *$T/Map, body: Code, flags: For_Flags) #expand {
    #if (flags & .REVERSE) != 0 {
        next_group := map.capacity / GROUP_SIZE;
        base: s64;
        bits: u32;

        while true {
            if bits == 0 {
                while next_group > 0 {
                    next_group -= 1;
                    base = next_group * GROUP_SIZE;
                    bits = match_full(map.control + base);
                    if bits != 0 break;
                }

                if bits == 0 break;
            }

            index := base + highest(bits);

            bits &= ~(cast(u32) 1 << (index - base));

            item := map.entries + index;

            `it_index := item.key;

            #if (flags & .POINTER) != 0 {
                `it := *item.value;
                #insert (remove = {
                    remove_slot(map, index);
                }) body;
            } else {
                `it := item.value;
                #insert (remove = {
                    remove_slot(map, index);
                }) body;
            }
        }
    } else {
        next_group: s64;
        groups := map.capacity / GROUP_SIZE;
        base: s64;
        bits: u32;

        while true {
            if bits == 0 {
                while next_group < groups {
                    base = next_group * GROUP_SIZE;
                    next_group += 1;
                    bits = match_full(map.control + base);
                    if bits != 0 break;
                }

                if bits == 0 break;
            }

            index := base + lowest(bits);

            bits &= bits - 1;

            item := map.entries + index;

            `it_index := item.key;

            #if (flags & .POINTER) != 0 {
                `it := *item.value;
                #insert (remove = {
                    remove_slot(map, index);
                }) body;
            } else {
                `it := item.value;
                #insert (remove = {
                    remove_slot(map, index);
                }) body;
            }
        }
    }
}

#scope_file
#import "Basic";

// How many slots a group holds. A map has at least this many.
GROUP_SIZE :: 16;

Digest :: #import "Extensions/Digest";
SIMD :: #import "Extensions/SIMD";

TOO_LARGE :: "Hash_Map: that many entries cannot be sized";

// Groups up to which a rebuild keeps its fill counts on the stack.
REBUILD_STACK_GROUPS :: 512;

// A control byte is EMPTY (never used since the last rebuild), DELETED (held an entry once), or
// the top seven bits of the spread hash of the entry in its slot. The top bit is what tells them apart.
EMPTY: u8 : 0xFF;
DELETED: u8 : 0x80;

#if SCALAR_GROUPS || OS == .WASM {
    // Each of these gives one bit per slot of the group at `group`, lowest slot first.
    match_tag :: inline (group: *u8, tag: u8) -> u32 {
        bits: u32;
        for 0..GROUP_SIZE - 1 if group[it] == tag bits |= cast(u32) 1 << it;
        return bits;
    }

    match_empty :: inline (group: *u8) -> u32 {
        bits: u32;
        for 0..GROUP_SIZE - 1 if group[it] == EMPTY bits |= cast(u32) 1 << it;
        return bits;
    }

    match_free :: inline (group: *u8) -> u32 {
        bits: u32;
        for 0..GROUP_SIZE - 1 if (group[it] & 0x80) != 0 bits |= cast(u32) 1 << it;
        return bits;
    }
} else {
    match_tag :: inline (group: *u8, tag: u8) -> u32 {
        return cast,no_check(u32) SIMD.to_bits(SIMD.eq(SIMD.load(SIMD.u8x16, group), tag));
    }

    match_empty :: inline (group: *u8) -> u32 {
        return cast,no_check(u32) SIMD.to_bits(SIMD.eq(SIMD.load(SIMD.u8x16, group), EMPTY));
    }

    match_free :: inline (group: *u8) -> u32 {
        return cast,no_check(u32) SIMD.to_bits(SIMD.ge(SIMD.load(SIMD.u8x16, group), DELETED));
    }
}

match_full :: inline (group: *u8) -> u32 {
    return ~match_free(group) & 0xFFFF;
}

lowest :: inline (bits: u32) -> s64 {
    return SIMD.trailing_zeros(cast(u64) bits);
}

highest :: inline (bits: u32) -> s64 {
    return 63 - SIMD.leading_zeros(cast(u64) bits);
}

// Entries a map of this many slots holds before it is rebuilt: seven eighths.
max_load :: inline (capacity: s64) -> s64 {
    return capacity - capacity / 8;
}

block_size :: inline (map: *Map) -> s64 {
    return entries_offset(map, map.capacity) + map.capacity * size_of(map.Entry);
}

// The entries follow the control bytes, at the next address their alignment allows.
entries_offset :: inline (map: *Map, capacity: s64) -> s64 {
    #if align_of(map.Entry) > 16 return align_forward(capacity, align_of(map.Entry));
    else return capacity;
}

// The default hash of a key: integers, enums, bools and pointers use `fx_hash`, strings use `xxh3`, and any other key (a
// struct, an array of numbers) is hashed as the bytes of the value. Such a key may hold only integers, enums and bools,
// with no padding between or after its fields: a string, a view or resizable array, a float or padding would make equal
// keys differ in their bytes, so the program does not compile; pass `hash` and `equal` for those.
default_hash :: (key: $K) -> u64 {
    #if K == string {
        return Digest.xxh3(key);
    } else #if type_info(K).type == .INTEGER || type_info(K).type == .ENUM || type_info(K).type == .BOOL || type_info(K).type == .POINTER {
        return Digest.fx_hash(key);
    } else #if type_info(K).type == .FLOAT {
        // Equal floats must hash alike, and positive and negative zero are equal.
        number: float64 = key;

        if number == 0 number = 0;

        return Digest.fx_hash((cast(*u64) *number).*);
    } else {
        #assert bytes_decide_equality(type_info(K)) "Hash_Map: a key that holds a string, a view or resizable array, a float or padding cannot be hashed as bytes; pass `hash` and `equal`";

        copy := key;

        return Digest.fx_hash(([] u8).{ size_of(K), cast(*u8) *copy });
    }
}

// Whether two values of the type are equal exactly when all their bytes are: it holds only integers, enums and bools,
// and its fields leave no gap between them or after the last.
bytes_decide_equality :: (info: *Type_Info) -> bool {
    if info.type == {
        case .INTEGER; #through;
        case .ENUM; #through;
        case .BOOL;
            return true;
        case .ARRAY;
            array := cast(*Type_Info_Array) info;

            return array.array_type == .FIXED && bytes_decide_equality(array.element_type);
        case .STRUCT;
            record := cast(*Type_Info_Struct) info;
            covered: s64;

            for member: record.members {
                if member.flags & .CONSTANT continue;

                if member.flags & .OVERLAY return false;

                // Fields come in declaration order, so a gap shows as an offset past what the fields so far cover.
                if member.offset_in_bytes != covered || !bytes_decide_equality(member.type) return false;

                covered += member.type.runtime_size;
            }

            return covered == record.runtime_size;
        case;
            return false;
    }
}

// The hash is used as it comes: the low bits pick the first group, and the top seven bits are the tag. A hash that
// leaves either end weak still gives right answers, only slower.
split_hash :: (map: *Map, key: map.Key) -> (start: s64, tag: u8) #no_aoc {
    hash := map.hash_function(key);

    return cast(s64) (hash & 0x7FFFFFFFFFFFFFFF), cast(u8) (hash >> 57);
}

// Probing visits groups at offsets 0, 1, 3, 6, ... from the first one, which reaches every
// group of a power-of-two map.
find_slot :: (map: *Map, key: map.Key) -> s64 {
    if map.capacity == 0 return -1;

    start, tag := split_hash(map, key);
    group_mask := map.capacity / GROUP_SIZE - 1;
    group := start & group_mask;
    stride: s64;

    while true {
        first := group * GROUP_SIZE;
        base := map.control + first;
        hits := match_tag(base, tag);

        while hits != 0 {
            slot := first + lowest(hits);
            hits &= hits - 1;
            if map.equal_function((map.entries + slot).key, key) return slot;
        }

        // A group with an empty slot never had to send a key onward, so the key is not here.
        if match_empty(base) != 0 return -1;

        stride += 1;
        group = (group + stride) & group_mask;
    }

    return -1;
}

// Like find_slot, and also leaves in `free_slot` the first empty or deleted slot on the way, the
// one a new key would take. The map is not empty, and always keeps an empty slot, so the walk
// ends.
locate :: (map: *Map, key: map.Key, start: s64, tag: u8, free_slot: *s64) -> s64 {
    group_mask := map.capacity / GROUP_SIZE - 1;
    group := start & group_mask;
    stride: s64;

    free_slot.* = -1;

    while true {
        first := group * GROUP_SIZE;
        base := map.control + first;
        hits := match_tag(base, tag);

        while hits != 0 {
            slot := first + lowest(hits);
            hits &= hits - 1;
            if map.equal_function((map.entries + slot).key, key) return slot;
        }

        if free_slot.* < 0 {
            free := match_free(base);
            if free != 0 free_slot.* = first + lowest(free);
        }

        if match_empty(base) != 0 return -1;

        stride += 1;
        group = (group + stride) & group_mask;
    }

    return -1;
}

// The first empty or deleted slot on the key's probe path.
first_free_slot :: (map: *Map, start: s64) -> s64 {
    group_mask := map.capacity / GROUP_SIZE - 1;
    group := start & group_mask;
    stride: s64;

    while true {
        free := match_free(map.control + group * GROUP_SIZE);
        if free != 0 return group * GROUP_SIZE + lowest(free);

        stride += 1;
        group = (group + stride) & group_mask;
    }

    return -1;
}

claim :: (map: *Map, key: map.Key, value: map.Value, start: s64, tag: u8, free_slot: s64) -> *map.Value {
    slot := free_slot;
    // `key` and `value` may point into the block a rebuild replaces, so it is freed once they are stored.
    old: *u8;
    old_size: s64;

    // Only an empty slot counts against the load limit: a deleted one was already spent. When
    // the limit is reached the map is rebuilt first, which moves where free slots are.
    if map.control[slot] == EMPTY && map.growth_left == 0 {
        if map.count < max_load(map.capacity) / 2 old, old_size = rebuild(map, map.capacity);
        else old, old_size = rebuild(map, map.capacity * 2);

        slot = first_free_slot(map, start);
    }

    if map.control[slot] == EMPTY map.growth_left -= 1;

    map.control[slot] = tag;

    item := map.entries + slot;
    item.key = key;
    item.value = value;
    map.count += 1;

    free_block(map, old, old_size);

    return *item.value;
}

// A slot whose group still has an empty one can be emptied: no probe ever went past that group.
// Otherwise it becomes deleted so probes carry on through it.
remove_slot :: (map: *Map, slot: s64) {
    assert(map.control[slot] & 0x80 == 0, "Extensions/Hash_Map: this entry was already removed");

    base := map.control + slot - (slot & (GROUP_SIZE - 1));

    if match_empty(base) != 0 {
        map.control[slot] = EMPTY;
        map.growth_left += 1;
    } else {
        map.control[slot] = DELETED;
    }

    map.count -= 1;
}

free_block :: (map: *Map, block: *u8, size: s64) {
    if block map.allocator.proc(.FREE, 0, size, block, map.allocator.data);
}

// Moves every entry into fresh storage of `new_capacity` slots, which drops the deleted slots.
// Returns the old block still allocated, for the caller to free with `free_block`.
rebuild :: (map: *Map, new_capacity: s64) -> old: *u8, old_size: s64 {
    assert(new_capacity >= GROUP_SIZE && new_capacity >= map.count);
    if !map.allocator.proc map.allocator = context.allocator;

    old_control := map.control;
    old_entries := map.entries;
    old_capacity := map.capacity;
    old_size := block_size(map);

    assert(new_capacity <= 0x7FFF_FFFF_FFFF_FFFF / (1 + size_of(map.Entry)), TOO_LARGE);
    size := entries_offset(map, new_capacity) + new_capacity * size_of(map.Entry);
    memory := map.allocator.proc(.ALLOCATE, size, 0, null, map.allocator.data);

    assert(memory != null, "hash map allocation failed");
    check_element_alignment(memory);

    map.control = cast(*u8) memory;
    map.entries = cast(*map.Entry) (map.control + entries_offset(map, new_capacity));
    map.capacity = new_capacity;
    memset(map.control, EMPTY, new_capacity);

    // The new block starts empty and only fills, so a group's next free slot is its fill count.
    // Reading the control bytes back to find it would load a group right after a byte store to
    // it, which the next entry of the same old group does (it lands in the same new group), and
    // such a load has to wait for the store.
    group_count := new_capacity / GROUP_SIZE;
    group_mask := group_count - 1;
    fill_stack: [REBUILD_STACK_GROUPS] u8 = ---;
    fills := fill_stack.data;

    if group_count > REBUILD_STACK_GROUPS {
        fills = map.allocator.proc(.ALLOCATE, group_count, 0, null, map.allocator.data);

        assert(fills != null, "hash map allocation failed");
    }

    memset(fills, 0, group_count);

    for slot: 0..old_capacity - 1 {
        if (old_control[slot] & 0x80) != 0 continue;

        old := old_entries + slot;
        start, tag := split_hash(map, old.key);
        group := start & group_mask;
        stride: s64;

        while fills[group] == GROUP_SIZE {
            stride += 1;
            group = (group + stride) & group_mask;
        }

        target := group * GROUP_SIZE + fills[group];

        fills[group] += 1;

        map.control[target] = tag;
        (map.entries + target).* = old.*;
    }

    if group_count > REBUILD_STACK_GROUPS map.allocator.proc(.FREE, 0, group_count, fills, map.allocator.data);

    map.growth_left = max_load(new_capacity) - map.count;

    return old_control, old_size;
}

#import "internal/allocation/element-alignment";
