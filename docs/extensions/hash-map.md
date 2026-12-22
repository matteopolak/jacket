# Hash_Map

`Extensions/Hash_Map` is a second hash map beside `Hash_Table`, for programs where the map is big or busy enough to matter. It follows the SwissTable design: each slot has one byte of metadata, a lookup compares sixteen of those bytes with a single vector instruction, and each key is stored only once.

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

`reserve(*map, n)` makes room for `n` entries at once, so that filling an empty map that far never rebuilds it, and `clear` empties a map but keeps its memory.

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

Hashing bytes is only right when equal keys have equal bytes. For a struct that holds a string, a view, a resizable array or a float, or that has padding, the program doesn't compile until you also pass `hash`, a `(Key) -> u64`. The map uses all 64 bits of it, the low ones to choose where to start looking and the top seven as the tag it compares, so a hash that's weak at either end still gives right answers, only slowly. The fast hashes in [`Extensions/Digest`](digest.md) work, both as a whole (`hash = Digest.fnv1a` for string keys) and inside one of your own with `Digest.combine`. The defaults are `fx_hash` for integers, enums, `bool`, pointers, floats and byte-hashed structs, and `xxh3` for strings.

## Inside the map

The map is a single allocation: one control byte per slot, followed by the entries. A control byte is `EMPTY` (`0xFF`), `DELETED` (`0x80`) or the top seven bits of the key's hash. A lookup starts at the group of sixteen slots picked by the low bits of the hash and compares all sixteen control bytes with the tag at once, then compares keys only where the tag matched. A group with an empty slot ends the search, because no key ever had to probe past it, and otherwise the search moves on by triangular steps.

The map grows when it is seven eighths full. Removing a key marks its slot `EMPTY` if the group already has an empty slot and `DELETED` if not, since a probe may have passed through a full group. When the free slots run out, a map with fewer than half its limit live is rebuilt at the same size, which clears the deleted ones, and a fuller map doubles.

The vector compare has a plain-loop twin with the same layout, used on wasm and when you ask for it, and `tests/agreement.jai` checks both against `Hash_Table`:

```jai
#import "Basic";
Map :: #import "Extensions/Hash_Map"(SCALAR_GROUPS = true);

main :: () {
    squares: Map.Map(int, int);
    defer Map.free(*squares);

    for 1..100 Map.insert(*squares, it, it * it);
    print("% % %\n", squares.count, squares.capacity, Map.get(*squares, 12));
}
```

## Compared with `Hash_Table`

`Hash_Table` keeps each entry's hash beside its key and value and probes one slot at a time, growing at 70% full, and `table_add` will keep several entries for one key. `Hash_Map` stores a key once, and `insert` replaces.

`benchmarks/compare/hash-map` times inserts, hits, misses, churn (removing the oldest key and inserting a new one) and iteration over random `s64` keys, and inserts and hits over string keys, at 1,000, 100,000 and 1,000,000 entries:

<!-- bench-results:hash-map -->
| Workload | hash_map | hash_table |
| --- | --- | --- |
| insert_1k | 14.9 ns | 11.6 ns 0.78x |
| insert_100k | 14.2 ns | 26.7 ns 1.89x |
| insert_1m | 20.4 ns | 36.2 ns 1.78x |
| hit_1k | 5.48 ns | 6.85 ns 1.25x |
| hit_100k | 7.19 ns | 8.04 ns 1.12x |
| hit_1m | 21.6 ns | 22.5 ns 1.04x |
| miss_1k | 5.51 ns | 5.98 ns 1.09x |
| miss_100k | 10.1 ns | 12.3 ns 1.21x |
| miss_1m | 8.01 ns | 34.3 ns 4.29x |
| churn_1k | 20.7 ns | 17.8 ns 0.86x |
| churn_100k | 22.8 ns | 36.7 ns 1.61x |
| churn_1m | 48.7 ns | 66.9 ns 1.37x |
| iterate_1k | 0.63 ns | 1.22 ns 1.94x |
| iterate_100k | 0.8 ns | 5.49 ns 6.85x |
| iterate_1m | 2.08 ns | 5.04 ns 2.42x |
| string_insert_1k | 18.7 ns | 22.2 ns 1.18x |
| string_insert_100k | 19.6 ns | 40.7 ns 2.07x |
| string_insert_1m | 37.6 ns | 58.4 ns 1.55x |
| string_hit_1k | 12.2 ns | 15.4 ns 1.26x |
| string_hit_100k | 18.4 ns | 22.5 ns 1.22x |
| string_hit_1m | 44 ns | 48.5 ns 1.10x |

Time per item; the ratio is to hash_map, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py hash-map --libraries hash_map,hash_table --per-item`.
<!-- /bench-results:hash-map -->

`Hash_Map` gains most when the map no longer fits in cache: a miss usually ends after one group, removed slots are reused and iteration skips empty groups. `Hash_Table` is faster at inserting into and churning small maps, where `Hash_Map` rebuilds several times on the way up and has to hash every key again, while `Hash_Table` has kept the hashes.

## Credits

Probing sixteen slots at a time is the SwissTable technique of Google's Abseil (Apache-2.0), as used by Rust's [hashbrown](https://github.com/rust-lang/hashbrown) (MIT OR Apache-2.0). See [Third-party material](../third-party.md) for every credit in the repository.
