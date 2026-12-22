// Sorting, ordering and reordering, for every kind of key.
#import "Basic";
R :: #import "Extensions/Radix_Sort";

check_sorted :: (input: [] $T, expected: [] T, loc := #caller_location) {
    values: [..] T;

    defer array_free(values);

    for input array_add(*values, it);

    R.sort(values);
    assert(values.count == expected.count, "count", loc = loc);

    for expected assert(values[it_index] == it, "sorted value", loc = loc);
}

main :: () {
    #assert !#exists(R.radix_passes);
    #assert !#exists(R.to_key);

    check_sorted(u8.[255, 0, 7, 7, 1], u8.[0, 1, 7, 7, 255]);
    check_sorted(u16.[65535, 256, 255, 0], u16.[0, 255, 256, 65535]);
    check_sorted(u32.[0xffffffff, 0, 256, 1, 255, 0x80000000, 65536], u32.[0, 1, 255, 256, 65536, 0x80000000, 0xffffffff]);
    check_sorted(u64.[0xffffffffffffffff, 0, 0x100000000, 1], u64.[0, 1, 0x100000000, 0xffffffffffffffff]);
    check_sorted(s8.[127, -128, 0, -1], s8.[-128, -1, 0, 127]);
    check_sorted(s16.[1, -1, -32768, 32767], s16.[-32768, -1, 1, 32767]);
    check_sorted(s32.[5, -5, 0, -2147483648, 2147483647], s32.[-2147483648, -5, 0, 5, 2147483647]);
    check_sorted(s64.[0x7fffffffffffffff, -1, 0, -9223372036854775808], s64.[-9223372036854775808, -1, 0, 0x7fffffffffffffff]);
    check_sorted(int.[3, -3], int.[-3, 3]);
    check_sorted(float.[3.5, -100, 0, 1, -1, 3.5, 0.25, -0.25], float.[-100, -1, -0.25, 0, 0.25, 1, 3.5, 3.5]);
    check_sorted(float64.[1.0e300, -1.0e300, 0, -2.5, 1.0e-300], float64.[-1.0e300, -2.5, 0, 1.0e-300, 1.0e300]);

    // Empty and single-element inputs.
    nothing: [] u32;

    R.sort(nothing);
    assert(R.sorted_order(nothing).count == 0);
    R.reorder(nothing, .[]);
    one := s32.[-4];

    R.sort(one);
    single := R.sorted_order(one);

    assert(one[0] == -4 && single.count == 1 && single[0] == 0);
    array_free(single);

    // Keys that share every byte but one, and keys that are all equal: the passes that are skipped change nothing.
    check_sorted(u64.[0x0100000000, 0x0000000000, 0x0200000000], u64.[0, 0x0100000000, 0x0200000000]);
    check_sorted(s32.[9, 9, 9], s32.[9, 9, 9]);

    // The sign of zero and NaN: -0 before +0, a NaN with the sign set first, one without it last, and every bit kept.
    bits := u32.[0x7fc00001, 0x00000000, 0x80000000, 0xffc00002, 0x3f800000];
    specials := ([] float32).{ bits.count, cast(*float32) bits.data };

    R.sort(specials);
    expected_bits := u32.[0xffc00002, 0x80000000, 0x00000000, 0x3f800000, 0x7fc00001];
    for expected_bits assert(bits[it_index] == it);

    // The order leaves the keys alone, keeps equal keys in input order and applies to other arrays.
    scores := float64.[2.5, -1, 9, -1, 0];
    names := string.["b", "a1", "d", "a2", "c"];
    order := R.sorted_order(scores);

    defer array_free(order);

    assert(scores[0] == 2.5 && scores[4] == 0, "sorted_order changes its keys");
    expected_order := u32.[1, 3, 4, 0, 2];
    for expected_order assert(order[it_index] == it);

    R.reorder(names, order);
    expected_names := string.["a1", "a2", "c", "b", "d"];
    for expected_names assert(names[it_index] == it);

    R.reorder(scores, order);
    for i: 1..scores.count - 1 assert(scores[i - 1] <= scores[i]);

    // Scratch memory comes from the given allocator and the result belongs to it too.
    temporary := R.sorted_order(u32.[3, 1, 2], allocator = temp);

    assert(temporary[0] == 1 && temporary[1] == 2 && temporary[2] == 0);

    print("ok\n");
}

// Ours: Extensions/Radix_Sort is Jacket's own API.
//= stdout
//| ok
//= stderr
