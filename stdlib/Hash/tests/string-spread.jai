// The low bits of a string's hash choose its slot in a `Table`, so strings that differ only in the high bits of their
// bytes (such as the case of a letter) must still land in different slots.
// Ours: a string hash keeps the high bits of every byte in the low bits that pick a table slot.
#import "Basic";
Hash :: #import "Hash";

slots_used :: (keys: [] string, slots: int) -> int {
    seen := NewArray(slots, bool);

    defer array_free(seen);

    used := 0;

    for keys {
        slot := cast(s64) Hash.get_hash(it) & (slots - 1);

        if !seen[slot] {
            seen[slot] = true;
            used += 1;
        }
    }

    return used;
}

main :: () {
    // 24 case variants of one word in 64 slots: a random hash fills about 20.
    variants: [..] string;

    defer array_free(variants);

    for 0..23 {
        word := copy_string("abcdef");

        for bit: 0..5 if it & (1 << bit) word[bit] -= 32;

        array_add(*variants, word);
    }

    used := slots_used(variants, 64);

    assert(used >= 14, "24 case variants used only % of 64 slots", used);

    // Keys of two letters and a counter in 32 slots, the size a new table starts at: a random hash fills about 16.
    pairs: [..] string;

    defer array_free(pairs);

    for 0..23 {
        word := copy_string("ab");

        if it & 1 word[0] -= 32;
        if it & 2 word[1] -= 32;

        array_add(*pairs, tprint("%_%", word, it >> 2));
    }

    used = slots_used(pairs, 32);

    assert(used >= 11, "24 keys used only % of 32 slots", used);

    assert(Hash.get_hash("same") == Hash.get_hash("same"));
    assert(Hash.get_hash("same") != Hash.get_hash("Same"));

    print("ok\n");
}

//= stdout
//| ok
//= stderr
