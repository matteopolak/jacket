# Radix_Sort

`Extensions/Radix_Sort` sorts numbers by their bytes rather than comparing them, so the time grows linearly with the count and large arrays sort several times faster than with a comparison sort.

```jai
#import "Basic";
#import "Extensions/Radix_Sort";

main :: () {
    values := s32.[40, -7, 19];
    sort(values);
    print("%\n", values);

    scores := float64.[2.5, -1, 9];
    names := string.["bo", "al", "cy"];
    order := sorted_order(scores);                // `scores` is unchanged
    defer array_free(order);
    reorder(names, order);
    print("% % %\n", order, names, scores);
}
```

```text
[-7, 19, 40]
[1, 0, 2] ["al", "bo", "cy"] [2.5, -1, 9]
```

`sort` sorts in place, smallest first, `sorted_order` returns the indices that would sort the keys as a `[] u32` you free and `reorder(values, order)` makes the new `values[i]` the old `values[order[i]]`. Keys are integers of any size, `float32` or `float64`, and equal keys keep their order, so sorting by a second key and then a first orders by both. For floats `-0.0` comes before `0.0` and NaNs with the sign bit set come first, the others last, and no value's bits change.

Each takes an optional `allocator`, `sort` and `reorder` freeing their scratch memory before returning. A byte that is the same in every key costs no pass, so small numbers in a wide type sort as fast as in a narrow one, apart from the memory moved.

It replaces the `RadixSort` module: `sort(*sorter, values)` with `rank(*sorter, i)` is `order := sorted_order(values)` with `order[i]`, and `free_resources` is `array_free(order)`.
