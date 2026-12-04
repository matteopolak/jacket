#import "Basic";

// Scratch state for radix sorting, which orders the numbers in an array by their bytes rather than by comparing them.
//
// `sort` does not move the input. It fills a table of ranks: after sorting, `rank(*sorter, i)` (also
// `sorter[i]`) is the index in the input of the element that belongs at position `i`. Use the ranks to read
// the input in order, or `reorder` to rearrange a dynamic array to match. The sort is stable, linear in the
// input size and needs one pass per byte of the element type, so it beats comparison sorts on large arrays
// of `u32`, `u64` and `float`. Signed integers are not supported: convert them first.
//
// The rank tables are allocated by `sort` (from `allocator`, or `context.allocator` when it is unset) and
// reused by later sorts of the same or a smaller size. Release them with `free_resources`.
//
// ```jai
// sorter: RadixSort;
// values := u32.[40, 7, 19];
// sort(*sorter, values);
// assert(sorter[0] == 1 && sorter[1] == 2 && sorter[2] == 0); // 7, 19, 40
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3168]
RadixSort :: struct {
    ranks: [] u32;
    ranks2: [] u32;
    valid_ranks: bool;
    allocator: Allocator;
}

// Marks the ranks as stale, so `rank` and `reorder` refuse to use them until the next `sort`. The tables are kept.
reset :: (using radix: *RadixSort) {
    valid_ranks = false;
}

// Makes the rank tables hold `new_size` entries, allocating if they must grow, and marks the ranks as stale. `sort` calls this for you; call it first to allocate ahead of time.
resize :: (using radix: *RadixSort, new_size: u32) {
    if ranks.count == new_size return;
    if !allocator.proc allocator = context.allocator;

    resize_rank_buffer(*ranks, new_size, allocator);
    resize_rank_buffer(*ranks2, new_size, allocator);
    valid_ranks = false;
}

// Frees the rank tables and clears the ranks. The sorter can be used again afterwards, allocating anew.
// Sources: [@mintoya/open-jai, utils/stress.jai:3169]
free_resources :: (using radix: *RadixSort) {
    if ranks.data free_rank_buffer(ranks, allocator);
    if ranks2.data free_rank_buffer(ranks2, allocator);

    ranks = .{};
    ranks2 = .{};
    valid_ranks = false;
}

// The index in the sorted input of the `i`-th smallest element. Fails an assert when no sort has produced valid ranks or `i` is out of range.
// Sources: [@mintoya/open-jai, utils/stress.jai:3174]
rank :: (using radix: *RadixSort, i: int) -> u32 {
    assert(valid_ranks && i >= 0 && i < ranks.count);
    return ranks[i];
}

// The same as [rank]: the index in the sorted input of the `i`-th smallest element.
operator [] :: (using radix: RadixSort, i: int) -> u32 {
    return rank(*radix, i);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: *u32, count: u32) {
    sort_ranks(radix, input, count);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: *u64, count: u32) {
    sort_ranks(radix, input, count);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: *float, count: u32) {
    sort_ranks(radix, input, count);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: [] u32) {
    sort(radix, input.data, cast(u32) input.count);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: [] u64) {
    sort(radix, input.data, cast(u32) input.count);
}

// Ranks `count` numbers at `input` from smallest to largest, or all of an array view; supports `u32`, `u64` and `float`.
//
// The input is left as it is and the result is read back through `rank`. Equal values keep their input order. For
// `float`, `-0.0` sorts before `0.0` and NaNs sort to the ends by their bit pattern (positive ones last). An empty
// input (or a `null` pointer) gives valid, empty ranks: any earlier ranks are dropped, `reorder` of an empty
// array works and `rank` of any index fails its range assert. The count is a `u32`.
//
// ```jai
// sorter: RadixSort;
// values := float.[2.5, -1, 9, 0];
// sort(*sorter, values);
//
// smallest := values[rank(*sorter, 0)];
// largest := values[rank(*sorter, 3)];
// assert(smallest == -1 && largest == 9);
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3171]
sort :: (using radix: *RadixSort, input: [] float) {
    sort(radix, input.data, cast(u32) input.count);
}

// Rearranges a dynamic array into sorted order, using the ranks of the last `sort` of that array.
//
// A new array is built with the same allocator, the old storage is freed and `input` points to the new one,
// so earlier pointers into it are stale. The array must be the one that was sorted: a different count, or
// ranks that are not valid, fail an assert.
//
// ```jai
// values: [..] u64;
// array_add(*values, 30, 10, 20);
//
// sorter: RadixSort;
// sort(*sorter, values);
// reorder(*values, sorter);
// assert(values[0] == 10 && values[1] == 20 && values[2] == 30);
//
// free_resources(*sorter);
// array_free(values);
// ```
reorder :: (input: *[..] $T, radix: RadixSort) {
    assert(radix.valid_ranks && radix.ranks.count == input.count);
    result: [..] T;
    result.allocator = input.allocator;
    array_resize(*result, input.count, false);
    for index, i: radix.ranks result[i] = input.data[index];

    array_free(input.*);
    input.* = result;
}

// A built-in smoke test that sorts three numbers and asserts the ranks. It is not part of the sorting API.
radix_tests :: () {
    sorter: RadixSort;

    defer free_resources(*sorter);
    input: [3] u32 = .[9, 1, 4];

    sort(*sorter, input);
    assert(sorter.ranks[0] == 1 && sorter.ranks[1] == 2 && sorter.ranks[2] == 0);
}

#scope_file

resize_rank_buffer :: (buffer: *[] u32, size: u32, allocator: Allocator) {
    capacity: s64;
    raw: *u8;

    if buffer.data {
        raw = cast(*u8) buffer.data - 8;
        capacity = (cast(*s64) raw).*;
    }

    if size > capacity {
        grown := max(cast(s64) size, max(cast(s64) 16, capacity * 2));
        memory := allocator.proc(.RESIZE, grown * 4 + 8, capacity * 4 + 8, raw, allocator.data);

        assert(memory != null, "rank allocation failed");
        (cast(*s64) memory).* = grown;
        buffer.data = cast(*u32) (cast(*u8) memory + 8);
    }

    buffer.count = size;
}

free_rank_buffer :: (buffer: [] u32, allocator: Allocator) {
    raw := cast(*u8) buffer.data - 8;
    capacity := (cast(*s64) raw).*;
    allocator.proc(.FREE, 0, capacity * 4 + 8, raw, allocator.data);
}

sort_ranks :: (radix: *RadixSort, input: *$T, count: u32) {
    if !input || count == 0 {
        // Nothing to rank: the result is a valid, empty ordering, never the ranks of an earlier sort.
        resize(radix, 0);
        radix.valid_ranks = true;
        return;
    }

    resize(radix, count);
    for i: 0..cast(s64) count - 1 radix.ranks[i] = cast(u32) i;

    for pass: 0..size_of(T) - 1 {
        histogram: [256] u32;

        for index: radix.ranks {
            key := sortable_key(input + index);
            byte := (key >> (pass * 8)) & 255;
            histogram[byte] += 1;
        }

        offset: u32;

        for *frequency: histogram {
            next := offset + frequency.*;
            frequency.* = offset;
            offset = next;
        }

        for index: radix.ranks {
            key := sortable_key(input + index);
            byte := (key >> (pass * 8)) & 255;
            radix.ranks2[histogram[byte]] = index;
            histogram[byte] += 1;
        }

        swap(*radix.ranks, *radix.ranks2);
    }

    radix.valid_ranks = true;
}

sortable_key :: (input: *$T) -> u64 {
    #if T == float {
        bits := (cast(*u32) input).*;
        if (bits & 0x80000000) != 0 return cast(u64) ~bits;
        return cast(u64) (bits ^ 0x80000000);
    } else return cast(u64) input.*;
}
