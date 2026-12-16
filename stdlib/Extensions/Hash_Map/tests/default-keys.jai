// The default hash covers every kind of key the documentation lists, and the named fast hashes work as overrides.
#import "Basic";
Map :: #import "Extensions/Hash_Map";
Digest :: #import "Extensions/Digest";

Colour :: enum {
    RED;
    GREEN;
    BLUE;
}

Cell :: struct {
    x: s32;
    y: s32;
}

cell_equal :: (a: Cell, b: Cell) -> bool {
    return a.x == b.x && a.y == b.y;
}

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

main :: () {
    // Integers of every width, negative ones included.
    small: Map.Map(s8, int);

    defer Map.free(*small);

    for -100..100 Map.insert(*small, cast(s8) it, it);

    expect(small.count == 201 && Map.get(*small, -100) == -100 && Map.get(*small, 100) == 100, "s8 keys");

    wide: Map.Map(u64, int);

    defer Map.free(*wide);

    for 0..9999 Map.insert(*wide, cast(u64) it * 0x100000001, it);

    expect(wide.count == 10000 && Map.get(*wide, cast(u64) 777 * 0x100000001) == 777, "u64 keys with high bits");

    // Enums and bools.
    colours: Map.Map(Colour, string);

    defer Map.free(*colours);

    Map.insert(*colours, .GREEN, "g");
    Map.insert(*colours, .BLUE, "b");
    expect(Map.get(*colours, .GREEN) == "g" && Map.get(*colours, .BLUE) == "b" && !Map.contains(*colours, .RED), "enum keys");

    flags: Map.Map(bool, int);

    defer Map.free(*flags);

    Map.insert(*flags, true, 1);
    Map.insert(*flags, false, 0);
    expect(Map.get(*flags, true) == 1 && flags.count == 2, "bool keys");

    // Pointers.
    values: [4] int;
    pointers: Map.Map(*int, int);

    defer Map.free(*pointers);

    for 0..3 Map.insert(*pointers, *values[it], it);

    expect(pointers.count == 4 && Map.get(*pointers, *values[2]) == 2, "pointer keys");

    // Floats: equal values find each other, and positive and negative zero are one key.
    floats: Map.Map(float64, int);

    defer Map.free(*floats);

    zero: float64 = 0;
    negative_zero := -zero;

    Map.insert(*floats, zero, 1);
    Map.insert(*floats, 2.5, 2);
    expect(Map.get(*floats, negative_zero) == 1 && Map.get(*floats, 2.5) == 2, "float keys");

    // A struct is hashed as its bytes; it still needs an `equal`.
    cells: Map.Map(Cell, int, equal = cell_equal);

    defer Map.free(*cells);

    for x: 0..49 for y : 0..49 Map.insert(*cells, .{ cast(s32) x, cast(s32) y }, x * 100 + y);

    expect(cells.count == 2500 && Map.get(*cells, .{ 7, 9 }) == 709, "struct keys");

    // The fast hashes of Digest name directly as the hash of a table.
    by_fx: Map.Map(string, int, hash = Digest.fx_hash);

    defer Map.free(*by_fx);

    by_xxh: Map.Map(string, int, hash = Digest.xxh64);

    defer Map.free(*by_xxh);

    by_fnv: Map.Map(string, int, hash = Digest.fnv1a);

    defer Map.free(*by_fnv);

    for 0..999 {
        key := tprint("key-%", it);

        Map.insert(*by_fx, key, it);
        Map.insert(*by_xxh, key, it);
        Map.insert(*by_fnv, key, it);
    }

    expect(Map.get(*by_fx, "key-512") == 512 && by_fx.count == 1000, "fx_hash override");
    expect(Map.get(*by_xxh, "key-512") == 512 && by_xxh.count == 1000, "xxh64 override");
    expect(Map.get(*by_fnv, "key-512") == 512 && by_fnv.count == 1000, "fnv1a override");

    // A hash with no mixing at all stays correct (only slower).
    weak: Map.Map(int, int, hash = identity);

    defer Map.free(*weak);

    for 0..999 Map.insert(*weak, it, it);

    expect(weak.count == 1000 && Map.get(*weak, 999) == 999, "an identity hash");

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

identity :: (key: int) -> u64 {
    return cast(u64) key;
}

//= stdout
//| ok
