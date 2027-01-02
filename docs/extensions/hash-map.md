# Hash_Map

`Extensions/Hash_Map` is a second hash map beside `Hash_Table`, for programs where the map is big or busy enough to matter. It follows the SwissTable design, comparing sixteen slots at once with a vector instruction, and it stores each key once. It runs everywhere, wasm included.

Compared with `Hash_Table`, it gains most when the map no longer fits in cache, on lookups that miss and on iteration, and it reuses the slots of removed keys. `Hash_Table` is faster at inserting into and churning small maps, and its `table_add` can keep several entries for one key, where `insert` here replaces. The [comparisons page](comparisons.md#hash-maps) has the measurements.

Import it under a name, since its procedures have short names such as `insert`, `find` and `free`:

```jai
#import "Basic";
#import "String";
Map :: #import "Extensions/Hash_Map";
using,only(for_expansion) Map;

TEXT :: "the cat sat on the mat and the dog sat on the log";

main :: () {
    counts: Map.Map(string, int);
    defer Map.free(*counts);

    for split(TEXT, " ",, temp) Map.entry(*counts, it).* += 1;

    print("% different words\n", counts.count);
    print("the: %, cow: %\n", Map.get(*counts, "the"), Map.get(*counts, "cow"));

    for n, word: counts if n == 1 remove n;

    print("% of them appear more than once\n", counts.count);
}
```

```text
8 different words
the: 4, cow: 0
3 of them appear more than once
```

A zeroed `Map.Map(Key, Value)` is an empty map. It allocates on the first insert, with the allocator that's in the context at that moment, keeps using that allocator afterwards, and gives everything back in `free`.

## Looking things up

`entry` returns a pointer to the value of a key, adding a zeroed value if the key is new, which is why the word count above is one line. The second result says whether it was added. The other procedures cover the cases where you don't want that:

```jai
#import "Basic";
Map :: #import "Extensions/Hash_Map";

main :: () {
    ages: Map.Map(string, int);
    defer Map.free(*ages);

    Map.insert(*ages, "ada", 36);
    previous, replaced := Map.insert(*ages, "ada", 37);
    print("% %\n", previous, replaced);

    found := Map.find(*ages, "ada");
    found.* += 1;

    print("%\n", Map.get(*ages, "grace", default = -1));

    age, removed := Map.delete(*ages, "ada");
    print("% % %\n", age, removed, Map.contains(*ages, "ada"));
}
```

```text
36 true
-1
38 true false
```

`find` returns null for a missing key, `get` a copy of the value or the `default` you pass, and `contains` only the answer. A pointer from `find` or `entry` is good until an insert or `entry` rebuilds the map, so don't hold one across adding keys.

## Loops

`for` over a map is a `for_expansion` declared by the module, and a namespaced import doesn't bring it into scope, hence the `using,only(for_expansion) Map;` line in the first program. `it` is the value and `it_index` the key, or you name them as in `for n, word: counts`, and `for *` gives a pointer to the value. `remove` takes the current entry out without disturbing the walk. Adding or deleting by any other route inside the loop isn't supported. The order of the entries is whatever the layout happens to give, and it changes when the map grows.

`reserve(*map, n)` makes room for `n` entries at once, so that filling an empty map that far never rebuilds it, and `clear` empties a map but keeps its memory. The map grows when it is seven eighths full.

## Keys

Integers, enums, `bool`, pointers, strings and floats work as they are. Any other key is hashed as its bytes and compared with `==`, so a struct needs an `operator ==` or an `equal` argument:

```jai
#import "Basic";
Map :: #import "Extensions/Hash_Map";

Cell :: struct {
    x, y: s32;
}

same_cell :: (a: Cell, b: Cell) -> bool {
    return a.x == b.x && a.y == b.y;
}

main :: () {
    walls: Map.Map(Cell, bool, equal = same_cell);
    defer Map.free(*walls);

    Map.insert(*walls, .{ 2, 5 }, true);
    print("% %\n", Map.contains(*walls, .{ 2, 5 }), Map.contains(*walls, .{ 5, 2 }));
}
```

Hashing bytes is only right when equal keys have equal bytes. For a struct that holds a string, a view, a resizable array or a float, or that has padding, the program doesn't compile until you also pass `hash`, a `(Key) -> u64`. The map uses both the low and the high bits of the result, so a hash that's weak at either end still gives right answers, only slowly. The fast hashes in [`Extensions/Digest`](digest.md) work, both as a whole (`hash = Digest.fnv1a` for string keys) and inside one of your own with `Digest.combine`. The defaults are `fx_hash` for integers, enums, `bool`, pointers, floats and byte-hashed structs, and `xxh3` for strings.

## Credits

Probing sixteen slots at a time is the SwissTable technique of Google's Abseil (Apache-2.0), as used by Rust's [hashbrown](https://github.com/rust-lang/hashbrown) (MIT OR Apache-2.0). See [Third-party material](../third-party.md) for every credit in the repository.
