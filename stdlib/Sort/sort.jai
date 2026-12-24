#import "Basic";

// The introsort that `quick_sort` uses, and the insertion sort it finishes short ranges with; see IntroSort.
// Sources: [@jblow-stream-delivering-value-people, 1:19:22]
intro_sort :: Intro.intro_sort;
insertion_sort :: Intro.insertion_sort;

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
// Sources: [@jblow-stream-2022-06-01-elven-ring-got-be-one-these, 0:02:32], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:51:28], [@mimhufford/adventofcode, 2016/20.jai:13]
quick_sort :: (array: [] $T, f: (T, T) -> $R) -> [] T {
    intro_sort(array, f);
    return array;
} @MovesElements(sort)

// Sorts `array` in place with repeated passes that swap neighbours, and returns it. It is `O(n^2)`, so it suits short
// arrays; `quick_sort` is the one for large ones. Equal elements keep their order.
//
// - compare: `compare(a, b)` returns a positive number when `a` must go after `b`, as for `quick_sort`. Any numeric
//   return type will do.
//
// ```jai
// numbers := int.[5, 2, 9, 1];
// bubble_sort(numbers, (a: int, b: int) -> int {
//     return a - b;
// });
// assert(numbers[0] == 1 && numbers[3] == 9);
// ```
// Sources: [@grouflon/yae-jai, resources/animation.jai:308], [@ivo-balbaert/the_way_to_jai, examples/34/34.1_sorting.jai:20]
bubble_sort :: (array: [] $T, compare: (T, T) -> $R) -> [] T {
    // After each pass the largest element still unsorted is at the end, so the range to look at shrinks by one.
    end := array.count;

    while end > 1 {
        last_swap := 0;

        for index: 1..end - 1 {
            if compare(array[index - 1], array[index]) > 0 {
                array[index - 1], array[index] = array[index], array[index - 1];
                last_swap = index;
            }
        }

        // Everything from the last swap on is already in place; no swap means the array is sorted.
        end = last_swap;
    }

    return array;
}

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
// Sources: [@jblow-stream-2022-06-01-elven-ring-got-be-one-these, 0:02:32], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:51:28], [@mimhufford/adventofcode, 2016/20.jai:13]
quick_sort :: (array: [] $T, f: (T) -> $R) -> [] T {
    sort_by_key(array, f);
    return array;
} @MovesElements(sort)

// Sorts `array` in place with a comparator that also gets `value`, and returns it.
//
// `compare(a, b, value)` is a three-way comparison like the two-argument form's. Use it when the order
// depends on something the elements do not carry, such as the axis to compare along.
//
// ```jai
// by_distance :: (a: int, b: int, origin: int) -> int {
//     return (a - origin) * (a - origin) - (b - origin) * (b - origin);
// }
// numbers := int.[8, 1, 5, 4];
// quick_sort(numbers, 5, by_distance);
// assert(numbers[0] == 5 && numbers[3] == 1);
// ```
// Sources: [@jblow-stream-2022-06-01-elven-ring-got-be-one-these, 0:02:32], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:51:28], [@mimhufford/adventofcode, 2016/20.jai:13]
quick_sort :: (array: [] $T, value: $V, f: (T, T, V) -> $R) -> [] T {
    intro_sort(array, value, f);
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
// Sources: [@breush/sloubi-chess, src/display/smart-mover.jai:216], [@okmatija/prizm, source/annotations.jai:50], [@byteron/zeon, modules/Engine/render.jai:1942]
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
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 0:42:08], [@jblow-stream-2022-06-01-elven-ring-got-be-one-these, 0:02:32], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:51:28]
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

    check_element_alignment(pairs);

    defer free(pairs);

    for index: 0..array.count - 1 {
        pairs[index].key = key(array[index]);
        pairs[index].position = index;
        pairs[index].value = array[index];
    }

    intro_sort(view(pairs, array.count), by_key);

    for index: 0..array.count - 1 array[index] = pairs[index].value;
}

#scope_file
Strings :: #import "String";
Intro :: #import "IntroSort";

view :: (data: *$T, count: s64) -> [] T {
    result: [] T;
    result.data = data;
    result.count = count;
    return result;
}

#import "internal/allocation/element-alignment";
