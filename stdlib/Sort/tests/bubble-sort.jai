// `bubble_sort` orders an array in place by a three-way comparator, keeps equal elements in their order, and
// accepts any numeric comparator result.
#import "Basic";
#import "Sort";

Entry :: struct {
    key: s64;
    tag: s64;
}

by_key :: (a: Entry, b: Entry) -> s64 {
    return a.key - b.key;
}

main :: () {
    floats := float.[8, 108, 42, 5, 3.14, 17, -5, -272];
    result := bubble_sort(floats, compare_floats);

    assert(result.data == floats.data && result.count == floats.count, "the same view comes back");
    for 1..floats.count - 1 assert(floats[it - 1] <= floats[it], "floats are ascending");

    assert(floats[0] == -272 && floats[7] == 108);

    words := string.["the", "quick", "brown", "fox", "jumped", "over", "the", "lazy", "dog"];

    bubble_sort(words, compare_strings);
    assert(words[0] == "brown" && words[1] == "dog" && words[7] == "the" && words[8] == "the");

    // Equal keys keep their order.
    entries: [20] Entry;
    for *entries it.* = .{ (it_index * 7) % 4, it_index };

    bubble_sort(entries, by_key);

    for 1..entries.count - 1 {
        before := entries[it - 1];
        after := entries[it];
        assert(before.key < after.key || (before.key == after.key && before.tag < after.tag), "stable and ordered");
    }

    // Descending order, with a pointer element and an `s32` result.
    values := s64.[3, 9, 1, 5];
    pointers: [4] *s64;

    for 0..3 pointers[it] = *values[it];

    bubble_sort(pointers, (a: *s64, b: *s64) -> s32 {
        return cast(s32) (b.* - a.*);
    });
    assert(pointers[0].* == 9 && pointers[1].* == 5 && pointers[2].* == 3 && pointers[3].* == 1);

    // Nothing to do for an empty or one-element array.
    empty: [0] s64;

    bubble_sort(empty, (a: s64, b: s64) -> s64 {
        return a - b;
    });
    one := s64.[4];

    bubble_sort(one, (a: s64, b: s64) -> s64 {
        return a - b;
    });
    assert(one[0] == 4);

    print("ok\n");
}

// Cites: [@grouflon/yae-jai, resources/animation.jai:308], [@breush/sloubi-chess, src/display/smart-mover.jai:216]
//= stdout
//| ok
