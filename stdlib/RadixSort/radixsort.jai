#import "Basic";

// Scratch state for radix sorting, which orders the numbers in an array by their bytes rather than by comparing them.
//
// `sort` does not move the input. It fills a table of ranks: after sorting, `rank(*sorter, i)` is the
// index in the input of the element that belongs at position `i`. Use the ranks to read the input in order. The sort is stable, linear in the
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
// assert(rank(*sorter, 0) == 1 && rank(*sorter, 1) == 2 && rank(*sorter, 2) == 0); // 7, 19, 40
// free_resources(*sorter);
// ```
// Sources: [@mintoya/open-jai, utils/stress.jai:3168]
RadixSort :: struct {
    ranks: [] u32;
    ranks2: [] u32;
    valid_ranks: bool;
    allocator: Allocator;
}

// Frees the rank tables and clears the ranks. The sorter can be used again afterwards, allocating anew.
// Sources: [@mintoya/open-jai, utils/stress.jai:3169]
free_resources :: (radix: *RadixSort) {
    if radix.ranks.data free_rank_buffer(radix.ranks, radix.allocator);
    if radix.ranks2.data free_rank_buffer(radix.ranks2, radix.allocator);

    radix.ranks = .{};
    radix.ranks2 = .{};
    radix.valid_ranks = false;
}

// The index in the sorted input of the `i`-th smallest element. Fails an assert when no sort has produced valid ranks or `i` is out of range.
// Sources: [@mintoya/open-jai, utils/stress.jai:3174]
rank :: (radix: *RadixSort, i: int) -> u32 {
    assert(radix.valid_ranks && i >= 0 && i < radix.ranks.count);
    return radix.ranks[i];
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
sort :: (radix: *RadixSort, input: *u32, count: u32) {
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
sort :: (radix: *RadixSort, input: *u64, count: u32) {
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
sort :: (radix: *RadixSort, input: *float, count: u32) {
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
sort :: (radix: *RadixSort, input: [] u32) {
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
sort :: (radix: *RadixSort, input: [] u64) {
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
sort :: (radix: *RadixSort, input: [] float) {
    sort(radix, input.data, cast(u32) input.count);
}

#scope_file

// Makes the rank tables hold `new_size` entries, allocating if they must grow, and marks the ranks as stale.
size_tables :: (radix: *RadixSort, new_size: u32) {
    if radix.ranks.count == new_size return;
    if !radix.allocator.proc radix.allocator = context.allocator;

    resize_rank_buffer(*radix.ranks, new_size, radix.allocator);
    resize_rank_buffer(*radix.ranks2, new_size, radix.allocator);
    radix.valid_ranks = false;
}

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
        size_tables(radix, 0);
        radix.valid_ranks = true;
        return;
    }

    size_tables(radix, count);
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
