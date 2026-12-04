#import "Basic";

// Sorts an array view in place with a three-way comparator: negative, zero or positive.
// Quicksort partitions around a median of three; a range that nests too deep falls back to
// heap_sort, and short ranges finish with insertion_sort.
// Sources: [@code-341, program.jai:682], [@code-249, 2026/day1/day1.jai:34], [@code-405, jai/modules/jaison/generic.jai:191]
intro_sort :: (array: [] $T, f: (T, T) -> $R) {
    if array.count < 2 return;

    depth_budget: s64;
    remaining := array.count;

    while remaining > 1 {
        depth_budget += 2;
        remaining /= 2;
    }

    sort_range(array.data, array.count, depth_budget, f);
}

// Sorts an array view in place by insertion with a three-way comparator.
//
// It is stable and quadratic in the worst case, but fast for short arrays and for arrays that are nearly
// sorted. The array can be empty. `intro_sort` already uses it for short ranges. The comparator
// has the shape described at `quick_sort`.
// Sources: [@code-248, modules/Rematch/compile.jai:73], [@code-159, d09.jai:65], [@code-84, modules/Rematch/compile.jai:73]
insertion_sort :: (array: [] $T, f: (T, T) -> $R) {
    for i: 1..array.count - 1 {
        value := array[i];
        j := i;

        while j > 0 && f(array[j - 1], value) > 0 {
            array[j] = array[j - 1];
            j -= 1;
        }

        array[j] = value;
    }
}

// Sorts `array` in place and returns it. Equal elements may change places.
//
// - f: compares two elements: a negative number when the first goes first, a positive one when it goes
//   second, 0 for a tie.

// Sorts an array in place and returns the same view, so calls can be chained.
//
// There are two forms. `quick_sort(array, compare)` takes a three-way comparator, `compare(a, b)` returning a
// negative number when `a` goes first, zero when they tie and a positive number otherwise (any numeric
// return type will do). It is an introsort: quicksort that falls back to heap sort on bad input, so it is
// `O(n log n)` in the worst case, and it does not keep the order of equal elements. `quick_sort(array,
// key)` takes a procedure that gives each element a key compared with `<`; the key is computed once per
// element, and elements with equal keys do keep their order (it is stable). That form allocates a temporary
// copy with `context.allocator` and frees it before returning.
//
// A comparator should be consistent (a strict weak order). An inconsistent one gives an unspecified order,
// but the sort stays within the array and always finishes. Arrays of fewer than two elements are returned untouched.
//
// ```jai
// Person :: struct {
//     name: string;
//     age: int;
// }
// people := Person.[.{ "Ann", 31 }, .{ "Bo", 25 }, .{ "Cy", 31 }];
//
// by_age :: (a: Person, b: Person) -> int {
//     return a.age - b.age;
// }
// quick_sort(people, by_age);
// assert(people[0].name == "Bo");
//
// age_of :: (p: Person) -> int {
//     return p.age;
// }
// quick_sort(people, age_of); // stable: Ann stays before Cy
// assert(people[1].name == "Ann" && people[2].name == "Cy");
//
// numbers := int.[3, 1, 2];
// sorted := quick_sort(numbers, (a: int, b: int) -> int {
//     return a - b;
// });
// assert(sorted[0] == 1 && sorted[2] == 3 && sorted.data == numbers.data);
// ```
// Sources: [@code-265, 2016/20.jai:13], [@code-263, day01/part1.jai:47], [@code-186, triangle_bounding_volume_hierarchy.jai:81]
quick_sort :: (array: [] $T, f: (T, T) -> $R) -> [] T {
    intro_sort(array, f);
    return array;
} @MovesElements(sort)

// Sorts `array` in place by the key `f` gives for each element, and returns it.
//
// - f: gives the key to sort by for an element.

// Sorts an array in place and returns the same view, so calls can be chained.
//
// There are two forms. `quick_sort(array, compare)` takes a three-way comparator, `compare(a, b)` returning a
// negative number when `a` goes first, zero when they tie and a positive number otherwise (any numeric
// return type will do). It is an introsort: quicksort that falls back to heap sort on bad input, so it is
// `O(n log n)` in the worst case, and it does not keep the order of equal elements. `quick_sort(array,
// key)` takes a procedure that gives each element a key compared with `<`; the key is computed once per
// element, and elements with equal keys do keep their order (it is stable). That form allocates a temporary
// copy with `context.allocator` and frees it before returning.
//
// A comparator should be consistent (a strict weak order). An inconsistent one gives an unspecified order,
// but the sort stays within the array and always finishes. Arrays of fewer than two elements are returned untouched.
//
// ```jai
// Person :: struct {
//     name: string;
//     age: int;
// }
// people := Person.[.{ "Ann", 31 }, .{ "Bo", 25 }, .{ "Cy", 31 }];
//
// by_age :: (a: Person, b: Person) -> int {
//     return a.age - b.age;
// }
// quick_sort(people, by_age);
// assert(people[0].name == "Bo");
//
// age_of :: (p: Person) -> int {
//     return p.age;
// }
// quick_sort(people, age_of); // stable: Ann stays before Cy
// assert(people[1].name == "Ann" && people[2].name == "Cy");
//
// numbers := int.[3, 1, 2];
// sorted := quick_sort(numbers, (a: int, b: int) -> int {
//     return a - b;
// });
// assert(sorted[0] == 1 && sorted[2] == 3 && sorted.data == numbers.data);
// ```
// Sources: [@code-265, 2016/20.jai:13], [@code-263, day01/part1.jai:47], [@code-186, triangle_bounding_volume_hierarchy.jai:81]
quick_sort :: (array: [] $T, f: (T) -> $R) -> [] T {
    sort_by_key(array, f);
    return array;
} @MovesElements(sort)

// A three-way comparator for `quick_sort` and `intro_sort`: `-1`, `0` or `1` for `a < b`, a tie and `a > b`.
//
// The order is total: every `NaN` goes after all numbers (infinities included) and ties only with other
// `NaN`s, so a sort puts NaNs last. `-0.0` and `0.0` tie.
//
// ```jai
// values := float.[2.5, -1, 9];
// quick_sort(values, compare_floats);
// assert(values[0] == -1 && values[2] == 9);
//
// #import "Math";
// with_nan := float.[FLOAT32_NAN, 3, -2];
// quick_sort(with_nan, compare_floats);
// assert(with_nan[0] == -2 && with_nan[1] == 3 && with_nan[2] != with_nan[2]);
// ```
// Sources: [@code-39, src/display/smart-mover.jai:216], [@code-296, source/annotations.jai:50], [@code-44, modules/Engine/render.jai:1942]
compare_floats :: (a: float, b: float) -> s64 {
    // NaN is placed after every number and ties only with other NaNs, so the order is total.
    a_nan := a != a;
    b_nan := b != b;

    if a_nan return ifx b_nan then 0 else 1;
    if b_nan return -1;

    if a < b return -1;
    if a > b return 1;

    return 0;
}

// A three-way comparator for strings, `-1`, `0` or `1`, comparing bytes in order, so UTF-8 text sorts by code point and upper case comes before lower case. A string that is a prefix of another goes first.
//
// ```jai
// names := string.["pear", "Apple", "fig", "figs"];
// quick_sort(names, compare_strings);
// assert(names[0] == "Apple" && names[1] == "fig" && names[2] == "figs" && names[3] == "pear");
// ```
// Sources: [@code-265, 2020/21.jai:54], [@code-71, first.jai:273], [@code-154, editor/resource_browser.jai:39]
compare_strings :: (a: string, b: string) -> s64 {
    return Strings.compare(a, b);
}

#scope_module

// Sorts by a key computed once per element. Elements with equal keys keep their order.
sort_by_key :: (array: [] $T, key: (T) -> $R) {
    if array.count < 2 return;

    Keyed :: struct {
        key: R;
        position: s64;
        value: T;
    }

    by_key :: (a: Keyed, b: Keyed) -> s64 {
        if a.key < b.key return -1;
        if b.key < a.key return 1;
        if a.position < b.position return -1;
        if a.position > b.position return 1;

        return 0;
    }

    pairs := cast(*Keyed) alloc(array.count * size_of(Keyed));

    defer free(pairs);

    for index: 0..array.count - 1 {
        pairs[index].key = key(array[index]);
        pairs[index].position = index;
        pairs[index].value = array[index];
    }

    intro_sort(view(pairs, array.count), by_key);

    for index: 0..array.count - 1 array[index] = pairs[index].value;
}

heap_sort :: (array: [] $T, f: (T, T) -> $R) -> [] T {
    count := array.count;
    i := count / 2;

    while i > 0 {
        i -= 1;
        sift(array, i, count, f);
    }

    while count > 1 {
        count -= 1;
        swap(array.data, array.data + count);
        sift(array, 0, count, f);
    }

    return array;
}

#scope_file
Strings :: #import "String";

SHORT_RANGE :: 16;

view :: (data: *$T, count: s64) -> [] T {
    result: [] T;
    result.data = data;
    result.count = count;
    return result;
}

sift :: (array: [] $T, root: s64, count: s64, f: (T, T) -> $R) {
    index := root;
    while index * 2 + 1 < count {
        child := index * 2 + 1;
        if child + 1 < count && f(array[child], array[child + 1]) < 0 child += 1;
        if f(array[index], array[child]) >= 0 break;

        swap(array.data + index, array.data + child);
        index = child;
    }
}

sort_range :: (start: *$T, length: s64, depth_budget: s64, f: (T, T) -> $R) {
    data := start;
    count := length;
    budget := depth_budget;

    while count > SHORT_RANGE {
        if budget == 0 {
            heap_sort(view(data, count), f);
            return;
        }

        budget -= 1;
        split := partition(data, count, f);

        // Recurse into the smaller side, loop over the larger one.
        if split < count - split - 1 {
            sort_range(data, split, budget, f);
            data += split + 1;
            count -= split + 1;
        } else {
            sort_range(data + split + 1, count - split - 1, budget, f);
            count = split;
        }
    }

    insertion_sort(view(data, count), f);
}

// Needs count >= 3. Returns the final index of the pivot; no later element is smaller than it.
partition :: (data: *$T, count: s64, f: (T, T) -> $R) -> s64 {
    middle := count / 2;
    last := count - 1;

    if f(data[middle], data[0]) < 0 swap(data + middle, data);
    if f(data[last], data[0]) < 0 swap(data + last, data);
    if f(data[last], data[middle]) < 0 swap(data + last, data + middle);

    // The median sits beside the end. The scans also stop at the array ends, so an inconsistent comparator
    // can only give a poor split, never an access outside the range.
    swap(data + middle, data + last - 1);
    pivot := data[last - 1];

    low := 0;
    high := last - 1;

    while true {
        low += 1;
        while low < last - 1 && f(data[low], pivot) < 0 low += 1;

        high -= 1;
        while high > 0 && f(pivot, data[high]) < 0 high -= 1;
        if low >= high break;

        swap(data + low, data + high);
    }

    swap(data + low, data + last - 1);

    return low;
}
