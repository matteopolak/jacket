// Sorts numbers by their bytes instead of comparing them (a radix sort): the time grows linearly with the count, and
// large arrays sort several times faster than with a comparison sort.
//
// `sort` sorts an array in place. `sorted_order` leaves the keys alone and returns their order, which `reorder` applies
// to any array of the same length. Keys are integers of any size, `float32` or `float64`. Every result is stable: equal
// keys keep their input order.
//
// ```jai
// #import "Basic";
// #import "Extensions/Radix_Sort";
//
// scores := float64.[2.5, -1, 9];
// names := string.["bo", "al", "cy"];
// order := sorted_order(scores); // [1, 0, 2]
// defer array_free(order);
// reorder(names, order);
// assert(names[0] == "al" && names[2] == "cy");
// sort(scores);
// assert(scores[0] == -1 && scores[2] == 9);
// ```

// Sorts `values` from smallest to largest, in place. For floats, `-0.0` comes before `0.0`, NaNs with the sign bit set
// come first and the other NaNs last; no bit of any value changes. A scratch copy of `values` is taken from `allocator`
// and freed before the call returns.
//
// ```jai
// #import "Extensions/Radix_Sort";
// values := s32.[40, -7, 19];
// sort(values);
// assert(values[0] == -7 && values[1] == 19 && values[2] == 40);
// ```
sort :: (values: [] $T, allocator := context.allocator) {
    if values.count < 2 return;

    keys := bits_of(values);

    for *keys it.* = to_key(T, it.*);

    scratch := NewArray(keys.count, type_of(keys[0]), false, allocator = allocator);
    spare := scratch;
    sorted := keys;
    no_ranks, no_spare_ranks: [] u32;

    radix_passes(*sorted, *spare, *no_ranks, *no_spare_ranks, false);

    if sorted.data != keys.data memcpy(keys.data, sorted.data, keys.count * size_of(T));

    free(scratch.data, allocator);

    for *keys it.* = from_key(T, it.*);
}

// The order that sorts `keys`, without moving them: `keys[order[0]]` is the smallest, `keys[order[1]]` the next. Keys
// compare as in `sort`. The result comes from `allocator` and belongs to the caller. At most `0xffff_ffff` keys.
//
// ```jai
// #import "Basic";
// #import "Extensions/Radix_Sort";
// order := sorted_order(u64.[30, 10, 20]);
// defer array_free(order);
// assert(order[0] == 1 && order[1] == 2 && order[2] == 0);
// ```
sorted_order :: (keys: [] $T, allocator := context.allocator) -> [] u32 {
    assert(keys.count <= 0xffff_ffff, "Radix_Sort: too many keys for a u32 index");

    order := NewArray(keys.count, u32, false, allocator = allocator);

    for *order it.* = cast(u32) it_index;

    if keys.count < 2 return order;

    bits := bits_of(keys);
    first := NewArray(keys.count, type_of(bits[0]), false, allocator = allocator);
    second := NewArray(keys.count, type_of(bits[0]), false, allocator = allocator);
    other := NewArray(keys.count, u32, false, allocator = allocator);

    for bits first[it_index] = to_key(T, it);

    sorted := first;
    spare := second;
    spare_order := other;

    radix_passes(*sorted, *spare, *order, *spare_order, true);

    free(first.data, allocator);
    free(second.data, allocator);
    free(spare_order.data, allocator);

    return order;
}

// Moves `values` into the order `order` gives, in place: the new `values[i]` is the old `values[order[i]]`. `order` is
// what `sorted_order` returned for an array of the same length. A scratch copy of `values` is taken from `allocator` and
// freed before the call returns.
//
// ```jai
// #import "Extensions/Radix_Sort";
// names := string.["c", "a", "b"];
// reorder(names, u32.[1, 2, 0]);
// assert(names[0] == "a" && names[1] == "b" && names[2] == "c");
// ```
reorder :: (values: [] $T, order: [] u32, allocator := context.allocator) {
    assert(values.count == order.count, "Radix_Sort: the order is for an array of another length");

    if values.count < 2 return;

    old := NewArray(values.count, T, false, allocator = allocator);

    memcpy(old.data, values.data, values.count * size_of(T));

    for order values[it_index] = old[it];

    free(old.data, allocator);
}

#scope_file
#import "Basic";

// The same memory as unsigned integers of the size of `T`.
bits_of :: (values: [] $T) -> [] Unsigned(size_of(T)).Bits {
    #assert T == u8 || T == u16 || T == u32 || T == u64 || T == s8 || T == s16 || T == s32 || T == s64 || T == float32 || T == float64
        "Radix_Sort: keys are integers, float32 or float64";

    return .{ values.count, cast(*Unsigned(size_of(T)).Bits) values.data };
}

Unsigned :: struct(size: int) {
    #if size == 1 Bits :: u8;
    else #if size == 2 Bits :: u16;
    else #if size == 4 Bits :: u32;
    else Bits :: u64;
}

// The unsigned number that sorts where the value of type `T` with these bits belongs: signed integers have their sign bit
// flipped; negative floats have every bit flipped, the others only the sign bit.
to_key :: inline ($T: Type, bits: $K) -> K {
    sign := cast(K) 1 << (size_of(K) * 8 - 1);

    #if T == float32 || T == float64 return ifx bits & sign then ~bits else bits | sign;
    else #if T == s8 || T == s16 || T == s32 || T == s64 return bits ^ sign;
    else return bits;
}

from_key :: inline ($T: Type, key: $K) -> K {
    sign := cast(K) 1 << (size_of(K) * 8 - 1);

    #if T == float32 || T == float64 return ifx key & sign then key ^ sign else ~key;
    else #if T == s8 || T == s16 || T == s32 || T == s64 return key ^ sign;
    else return key;
}

// One stable pass per byte of the key, lowest first, moving `ranks` with the keys when `$ranked`. Each pass swaps the two
// pairs of arrays, so the result is wherever `keys` and `ranks` point on return. There are at least two keys.
radix_passes :: (keys: *[] $K, spare: *[] K, ranks: *[] u32, spare_ranks: *[] u32, $ranked: bool) {
    BYTES :: size_of(K);
    count := keys.count;
    counts: [BYTES][256] u32;

    for key: keys.* {
        for byte: 0..BYTES - 1 counts[byte][(key >> (byte * 8)) & 255] += 1;
    }

    for byte: 0..BYTES - 1 {
        shift := byte * 8;
        slots := *counts[byte];

        // Every key has the same byte here: the pass would move nothing.
        if slots.*[(keys.*[0] >> shift) & 255] == count continue;

        offset: u32;

        for *slots.* {
            found := it.*;
            it.* = offset;
            offset += found;
        }

        for key: keys.* {
            index := (key >> shift) & 255;
            slot := slots.*[index];

            slots.*[index] += 1;
            spare.*[slot] = key;

            #if ranked spare_ranks.*[slot] = ranks.*[it_index];
        }

        keys.*, spare.* = spare.*, keys.*;

        #if ranked {
            ranks.*, spare_ranks.* = spare_ranks.*, ranks.*;
        }
    }
}
