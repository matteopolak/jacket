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

`benchmarks/compare/hash-map` measures insert, hit, miss, churn (remove the oldest key, insert a new one) and iterate over random `s64` keys, and insert and hit over string keys, at 1,000, 100,000 and 1,000,000 entries. The community map is not measured because it returns wrong answers. Hash_Map wins most once the map outgrows the cache: a miss ends after one group, removed slots are reused, and iteration skips empty groups. Hash_Table is faster at inserting into and churning small maps, because a small Hash_Map rebuilds several times on the way up and rehashes every key, where Hash_Table keeps the hash in its entries. See [library comparisons](../tools/library-comparisons.md).

## Using it

Import it namespaced:

```jai
Map :: #import "Extensions/Hash_Map";

ages: Map.Map(string, int);
defer Map.free(*ages);

previous, replaced := Map.insert(*ages, "ada", 36);  // 0, false
value := Map.find(*ages, "ada");                     // *int, null when missing
age := Map.get(*ages, "ada", default = 0);
slot, added := Map.entry(*ages, "grace");            // *int to a new zeroed value
old, removed := Map.delete(*ages, "ada");

for value, name: ages print("% is %\n", name, value);   // `it_index` is the key
for ages if it < 18 remove it;                          // removal inside the loop is supported
```

`Map.Map(Key, Value, hash, equal)` takes an optional hash `(Key) -> u64` and an optional equality `(Key, Key) -> bool`. Without them, integers, enums, bools and pointers use `fx_hash` of `Extensions/Digest`, strings use `xxh3`, floats hash by value, and any other key (a struct) is hashed as its bytes, so a struct key needs an `equal` and no padding that differs between equal keys. The map uses the whole 64-bit hash as it comes: the low bits pick the first group and the top seven bits are the tag, so a custom hash should mix well at both ends. The fast hashes of Digest (`fx_hash`, `xxh3`, `xxh64`, `fnv1a`, `meow`) can be named directly (`hash = Digest.fnv1a`); the doc comment of `Map` shows a custom key.

- A map is zero-initialized and allocates on first insert.
- Iteration order is not stable.
- An insert that rebuilds the map invalidates pointers from `find` and `entry`.
- `remove it` inside a `for` loop never rebuilds, so the loop stays valid. Adding inside the loop is not supported.

## Layout and probing

- One allocation holds `capacity` control bytes, then `capacity` entries. A control byte is `EMPTY` (`0xFF`), `DELETED` (`0x80`) or the top seven bits of the hash.
- Lookup starts at the group chosen by the low hash bits and compares its 16 control bytes against the tag in one SIMD compare; keys are compared only for those candidates. A group with an `EMPTY` slot ends the search; otherwise probing moves by triangular offsets.
- The load limit is 7/8. Removing marks a slot `EMPTY` if its group already has an empty slot, `DELETED` otherwise. When `growth_left` reaches zero the map is rebuilt at the same size (dropping tombstones) if at most half the limit is live, and doubled otherwise.
- `for` walks groups by occupied-slot bits and skips empty groups.
- Group compares have SIMD and scalar versions with identical layouts. The scalar one is used with `SCALAR_GROUPS = true` or `OS == .WASM`. `tests/agreement.jai` runs both against `Hash_Table`.

```jai
Plain :: #import "Extensions/Hash_Map"(SCALAR_GROUPS = true);
```

## Credits

Probing sixteen slots at a time is the SwissTable technique of Google's Abseil (Apache-2.0), as used by Rust's [hashbrown](https://github.com/rust-lang/hashbrown) (MIT OR Apache-2.0). See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

- Probe, insert and remove logic is in `module.jai` below `#scope_file` (`find_slot`, `locate`, `claim`, `remove_slot`, `rebuild`). A map with capacity must always keep one `EMPTY` slot or probing never ends; `max_load` guarantees it.
- Changing the group size means changing `GROUP_SIZE`, the vector type and the `u32` masks together.
- A new group scan needs scalar and vector versions and a check in `tests/agreement.jai`.
- Tests: `jacket test --path stdlib/Extensions/Hash_Map`. Add `--interp` or the wasm runner for other modes.
