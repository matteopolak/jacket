# Hash_Map

`Extensions/Hash_Map` is an opt-in hash map in the SwissTable design: one byte of metadata per slot, sixteen slots checked per step with one vector compare, and each key stored once.

## Compared with other libraries

| | Hash_Map | Hash_Table | [666rayen999 hash_map](https://github.com/666rayen999/hash_map) |
| --- | --- | --- | --- |
| Layout | one allocation: control bytes, then entries; 16 slots per compare | one array of `hash, key, value` entries, linear probing | three arrays inside the struct, Robin Hood probing |
| Grows | at 7/8 load | at 70% load | no; `insert` fails when full |
| Keys | any type, optional hash and equality | any type, optional hash and equality | enums, integers and strings |
| Lookup after inserts | correct | correct | misses keys moved by a swap |
| Removed slots reused | yes | yes | no |
| Remove while iterating | `remove it` | yes | no |
| Entry created on first use | `entry` | `find_or_add` | no |
| Reserve, clear, custom allocator | yes | yes | no |

<!-- bench-results:hash-map -->
| Workload | hash_map | hash_table |
| --- | --- | --- |
| insert_1k | 14.3 ns | 11.1 ns 0.78x |
| insert_100k | 13.5 ns | 25 ns 1.85x |
| insert_1m | 17.5 ns | 34.4 ns 1.96x |
| hit_1k | 5.23 ns | 6.55 ns 1.25x |
| hit_100k | 6.86 ns | 7.47 ns 1.09x |
| hit_1m | 17.8 ns | 20.2 ns 1.14x |
| miss_1k | 5.3 ns | 5.82 ns 1.10x |
| miss_100k | 9.84 ns | 11.8 ns 1.20x |
| miss_1m | 6.81 ns | 27.2 ns 3.99x |
| churn_1k | 20.3 ns | 17 ns 0.83x |
| churn_100k | 22.3 ns | 30.4 ns 1.36x |
| churn_1m | 39.9 ns | 61.9 ns 1.55x |
| iterate_1k | 0.613 ns | 1.18 ns 1.92x |
| iterate_100k | 0.775 ns | 5.58 ns 7.20x |
| iterate_1m | 1.96 ns | 5.08 ns 2.59x |
| string_insert_1k | 18.1 ns | 21.2 ns 1.17x |
| string_insert_100k | 18.5 ns | 39.9 ns 2.15x |
| string_insert_1m | 31.8 ns | 56.1 ns 1.76x |
| string_hit_1k | 11.7 ns | 15.2 ns 1.30x |
| string_hit_100k | 18.9 ns | 20.4 ns 1.08x |
| string_hit_1m | 37.3 ns | 46.2 ns 1.24x |

Time per item; the ratio is to hash_map, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-01; jacket e74a3c9ad; `library_compare.py hash-map --libraries hash_map,hash_table --per-item`.
<!-- /bench-results:hash-map -->

`benchmarks/compare/hash-map` measures insert, hit, miss, churn (remove the oldest key, insert a new one) and iterate over random `s64` keys, and insert and hit over string keys, at 1,000, 100,000 and 1,000,000 entries. The community map is not measured because it returns wrong answers. Hash_Map wins most once the map outgrows the cache: a miss ends after one group, removed slots are reused, and iteration skips empty groups. Hash_Table is faster at inserting into and churning small maps, because a small Hash_Map rebuilds several times on the way up and rehashes every key, where Hash_Table keeps the hash in its entries. See [library comparisons](../tools/library-comparisons.md).

## Using it

Import it namespaced:

```jai
Map :: #import "Extensions/Hash_Map";

ages: Map.Map(string, int);
defer Map.deinit(*ages);

previous, replaced := Map.insert(*ages, "ada", 36);  // 0, false
value := Map.find(*ages, "ada");                     // *int, null when missing
age := Map.get(*ages, "ada", default = 0);
slot, added := Map.entry(*ages, "grace");            // *int to a new zeroed value
old, removed := Map.delete(*ages, "ada");

for value, name: ages print("% is %\n", name, value);   // `it_index` is the key
for ages if it < 18 remove it;                          // removal inside the loop is supported
```

`Map.Map(Key, Value, hash, equal)` takes an optional hash `(Key) -> u32` and an optional equality `(Key, Key) -> bool`.

- A map is zero-initialized and allocates on first insert.
- Iteration order is not stable.
- An insert that rebuilds the map invalidates pointers from `find` and `entry`.
- `remove it` inside a `for` loop never rebuilds, so the loop stays valid. Adding inside the loop is not supported.

## Layout and probing

- One allocation holds `capacity` control bytes, then `capacity` entries. A control byte is `EMPTY` (`0xFF`), `DELETED` (`0x80`) or the top seven bits of the spread hash.
- Lookup starts at the group chosen by the low hash bits and compares its 16 control bytes against the tag in one SIMD compare; keys are compared only for those candidates. A group with an `EMPTY` slot ends the search; otherwise probing moves by triangular offsets.
- The load limit is 7/8. Removing marks a slot `EMPTY` if its group already has an empty slot, `DELETED` otherwise. When `growth_left` reaches zero the map is rebuilt at the same size (dropping tombstones) if at most half the limit is live, and doubled otherwise.
- `for` walks groups by occupied-slot bits and skips empty groups.
- Group compares have SIMD and scalar versions with identical layouts. The scalar one is used with `SCALAR_GROUPS = true` or `OS == .WASM`. `tests/agreement.jai` runs both against `Hash_Table`.

```jai
Plain :: #import "Extensions/Hash_Map"(SCALAR_GROUPS = true);
```

## Changing it

- Probe, insert and remove logic is in `module.jai` below `#scope_file` (`find_slot`, `locate`, `claim`, `remove_slot`, `rebuild`). A map with capacity must always keep one `EMPTY` slot or probing never ends; `max_load` guarantees it.
- Changing the group size means changing `GROUP_SIZE`, the vector type and the `u32` masks together.
- A new group scan needs scalar and vector versions and a check in `tests/agreement.jai`.
- Tests: `jacket test --path stdlib/Extensions/Hash_Map`. Add `--interp` or the wasm runner for other modes.
