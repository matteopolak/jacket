// `array_unordered_remove_by_value` removes every match in one pass, so a long array with many matches does not take
// quadratic time, and it leaves the same survivors in the same places as removing the first match again and again.
// Ours: removing every match is one pass over the array, and the survivors end up where removing the first match each time leaves them.
#import "Basic";

reference_remove :: (array: *[..] int, item: int) -> s64 {
    removed: s64;

    while true {
        index := -1;

        for array.* if it == item {
            index = it_index;
            break;
        }

        if index < 0 break;

        array_unordered_remove_by_index(array, index);
        removed += 1;
    }

    return removed;
}

main :: () {
    // Small arrays of every shape from a seeded sequence agree with the repeated-search reference.
    state: u32 = 12345;

    for round: 0..199 {
        a: [..] int;
        b: [..] int;

        defer array_free(a);
        defer array_free(b);

        count := round % 23;

        for 0..count - 1 {
            state = state * 1664525 + 1013904223;
            value := cast(int) ((state >> 16) % 4);

            array_add(*a, value);
            array_add(*b, value);
        }

        wanted := round % 4;
        removed := array_unordered_remove_by_value(*a, wanted);
        expected := reference_remove(*b, wanted);

        assert(removed == expected && a.count == b.count, "round %: removed % and %", round, removed, expected);

        for a assert(it == b[it_index] && it != wanted, "round %: survivor % differs", round, it_index);
    }

    // The first match only.
    values: [..] int;

    defer array_free(values);
    array_add(*values, 5, 1, 5, 1, 5);

    assert(array_unordered_remove_by_value(*values, 5, stop_after_first = true) == 1 && values.count == 4);
    assert(array_unordered_remove_by_value(*values, 9) == 0 && values.count == 4);

    // Half the array is matches at the far end: a search from the start for each one is quadratic, a single pass is not.
    big: [..] int;

    defer array_free(big);

    for 0..199_999 array_add(*big, it);
    for 0..199_999 array_add(*big, -1);

    assert(array_unordered_remove_by_value(*big, -1) == 200_000 && big.count == 200_000);

    for big assert(it == it_index, "survivor % moved", it_index);

    print("ok\n");
}

//= stdout
//| ok
//= stderr
