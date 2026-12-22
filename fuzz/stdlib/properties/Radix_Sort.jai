// `sort`, `sorted_order` and `reorder` agree with a stable insertion sort of the same keys.
fuzz_radix_sort_matches_plain_sort :: (r: *Rng) {
    // Eight bytes of the input make one key, so that keys can differ in every byte.
    input := gen(r, string);
    keys: [..] s64;

    defer array_free(keys);

    for 0..input.count / 8 - 1 array_add(*keys, (cast(*s64) (input.data + it * 8)).*);

    expected: [..] u32;

    defer array_free(expected);

    for keys {
        array_add(*expected, cast(u32) it_index);
        at := it_index;

        while at > 0 && keys[expected[at - 1]] > it {
            expected[at] = expected[at - 1];
            at -= 1;
        }

        expected[at] = cast(u32) it_index;
    }

    order := Target.sorted_order(keys);

    defer array_free(order);

    for expected assert(order[it_index] == it, "the order of a stable sort");

    moved: [..] s64;

    defer array_free(moved);

    for keys array_add(*moved, it);

    Target.reorder(moved, order);
    Target.sort(keys);

    for keys assert(moved[it_index] == it, "sort and reorder agree");
}
