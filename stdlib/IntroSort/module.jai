// The comparator sorts that Sort is built from, for callers that want a specific algorithm:
// `intro_sort` for general use, `insertion_sort` for short or nearly sorted arrays.
//
// ```jai
// values := int.[5, 2, 9, 1];
// intro_sort(values, (a: int, b: int) -> int {
//     return a - b;
// });
// assert(values[0] == 1 && values[3] == 9);
// ```

// Sorts an array view in place with a three-way comparator: negative, zero or positive.
// Quicksort partitions around a median of three; a range that nests too deep falls back to
// heap_sort, and short ranges finish with insertion_sort.
// Sources: [@rluba/uniform, program.jai:682], [@lungsin/advent-of-code, 2026/day1/day1.jai:34], [@tsoding/markut, jai/modules/jaison/generic.jai:191]
intro_sort :: (array: [] $T, f: (T, T) -> $R) {
    intro_sort(array, f, plain_compare);
}

// Sorts like `intro_sort(array, f)`, giving `value` to every comparison as the third argument. Use it
// when the order depends on something the elements do not carry, such as an axis or a lookup table.
//
// ```jai
// by_distance :: (a: int, b: int, origin: int) -> int {
//     return (a - origin) * (a - origin) - (b - origin) * (b - origin);
// }
// values := int.[8, 1, 5, 4];
// intro_sort(values, 5, by_distance);
// assert(values[0] == 5 && values[3] == 1);
// ```
// Sources: [@rluba/uniform, program.jai:682], [@lungsin/advent-of-code, 2026/day1/day1.jai:34], [@tsoding/markut, jai/modules/jaison/generic.jai:191]
intro_sort :: (array: [] $T, value: $V, f: (T, T, V) -> $R) {
    if array.count < 2 return;

    depth_budget: s64;
    remaining := array.count;

    while remaining > 1 {
        depth_budget += 2;
        remaining /= 2;
    }

    sort_range(array.data, array.count, depth_budget, value, f);
}

// Sorts an array view in place by insertion with a three-way comparator.
//
// It is stable and quadratic in the worst case, but fast for short arrays and for arrays that are nearly
// sorted. The array can be empty. `intro_sort` already uses it for short ranges. The comparator
// has the shape described at `quick_sort`.
// Sources: [@hadopire/adventofcode_2025, d09.jai:65], [@lunatoid/rematch, modules/Rematch/compile.jai:73], [@daseinphaos/rematch, modules/Rematch/compile.jai:73]
insertion_sort :: (array: [] $T, f: (T, T) -> $R) {
    insertion_sort(array, f, plain_compare);
}

// Sorts like `insertion_sort(array, f)`, giving `value` to every comparison as the third argument.
// Sources: [@hadopire/adventofcode_2025, d09.jai:65], [@lunatoid/rematch, modules/Rematch/compile.jai:73], [@daseinphaos/rematch, modules/Rematch/compile.jai:73]
insertion_sort :: (array: [] $T, value: $V, f: (T, T, V) -> $R) {
    for i: 1..array.count - 1 {
        item := array[i];
        j := i;

        while j > 0 && f(array[j - 1], item, value) > 0 {
            array[j] = array[j - 1];
            j -= 1;
        }

        array[j] = item;
    }
}

#scope_file
#import "Basic";

heap_sort :: (array: [] $T, value: $V, f: (T, T, V) -> $R) -> [] T {
    count := array.count;
    i := count / 2;

    while i > 0 {
        i -= 1;
        sift(array, i, count, value, f);
    }

    while count > 1 {
        count -= 1;
        swap(array.data, array.data + count);
        sift(array, 0, count, value, f);
    }

    return array;
}

SHORT_RANGE :: 16;

view :: (data: *$T, count: s64) -> [] T {
    result: [] T;
    result.data = data;
    result.count = count;
    return result;
}

plain_compare :: inline (a: $T, b: T, f: (T, T) -> $R) -> R {
    return f(a, b);
}

sift :: (array: [] $T, root: s64, count: s64, value: $V, f: (T, T, V) -> $R) {
    index := root;
    while index * 2 + 1 < count {
        child := index * 2 + 1;
        if child + 1 < count && f(array[child], array[child + 1], value) < 0 child += 1;
        if f(array[index], array[child], value) >= 0 break;

        swap(array.data + index, array.data + child);
        index = child;
    }
}

sort_range :: (start: *$T, length: s64, depth_budget: s64, value: $V, f: (T, T, V) -> $R) {
    data := start;
    count := length;
    budget := depth_budget;

    while count > SHORT_RANGE {
        if budget == 0 {
            heap_sort(view(data, count), value, f);
            return;
        }

        budget -= 1;
        split := partition(data, count, value, f);

        // Recurse into the smaller side, loop over the larger one.
        if split < count - split - 1 {
            sort_range(data, split, budget, value, f);
            data += split + 1;
            count -= split + 1;
        } else {
            sort_range(data + split + 1, count - split - 1, budget, value, f);
            count = split;
        }
    }

    insertion_sort(view(data, count), value, f);
}

// Needs count >= 3. Returns the final index of the pivot; no later element is smaller than it.
partition :: (data: *$T, count: s64, value: $V, f: (T, T, V) -> $R) -> s64 {
    middle := count / 2;
    last := count - 1;

    if f(data[middle], data[0], value) < 0 swap(data + middle, data);
    if f(data[last], data[0], value) < 0 swap(data + last, data);
    if f(data[last], data[middle], value) < 0 swap(data + last, data + middle);

    // The median sits beside the end. The scans also stop at the array ends, so an inconsistent comparator
    // can only give a poor split, never an access outside the range.
    swap(data + middle, data + last - 1);
    pivot := data[last - 1];

    low := 0;
    high := last - 1;

    while true {
        low += 1;
        while low < last - 1 && f(data[low], pivot, value) < 0 low += 1;

        high -= 1;
        while high > 0 && f(pivot, data[high], value) < 0 high -= 1;
        if low >= high break;

        swap(data + low, data + high);
    }

    swap(data + low, data + last - 1);

    return low;
}
