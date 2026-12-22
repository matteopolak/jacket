# Radix_Sort

`#import "Extensions/Radix_Sort"` sorts numbers by their bytes instead of comparing them. The time grows linearly with the count, so large arrays sort several times faster than with a comparison sort.

```jai
#import "Basic";
#import "Extensions/Radix_Sort";

values := s32.[40, -7, 19];
sort(values);                                 // -7, 19, 40

scores := float64.[2.5, -1, 9];
names := string.["bo", "al", "cy"];
order := sorted_order(scores);                // [1, 0, 2]; `scores` is unchanged
defer array_free(order);
reorder(names, order);                        // "al", "bo", "cy"
```

| Procedure | What it does |
| --- | --- |
| `sort(values)` | sorts in place, smallest first |
| `sorted_order(keys)` | the indices that sort `keys`, as a `[] u32` you free; `keys` is unchanged |
| `reorder(values, order)` | in place, the new `values[i]` is the old `values[order[i]]` |

Keys are integers of any size, `float32` or `float64`. Equal keys keep their input order, so sorting by a second key and then by a first one orders by both. For floats, `-0.0` comes before `0.0`, NaNs with the sign bit set come first and the other NaNs last, and no bit of any value changes.

Each procedure takes an optional `allocator`. `sort` and `reorder` free their scratch memory before returning; the result of `sorted_order` comes from that allocator. A byte that is the same in every key costs no pass, so small numbers in a wide type sort as fast as in a narrow one, apart from the memory moved.

## Moved

This replaces the `RadixSort` module. `sort(*sorter, values)` with `rank(*sorter, i)` is `order := sorted_order(values)` with `order[i]`, and `free_resources` is `array_free(order)`.
