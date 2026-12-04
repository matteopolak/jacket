# for loops and for_expansion

The `for` statement over ranges, arrays and custom iterators, and the `for_expansion` macros that define how a type is iterated.

## Array iteration

Use `for item: collection` to iterate over a collection. [@jblow-2023-05-15-treemap-viewer-part-3, 1:32:29]

A named iterator can also be written as `for foo: VALUES { ... }`. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369114]

In `for val, i : my_list`, `val` is a copy of the array element, so update the array through `my_list[i]`. [@reddit-2024-06-24-how-square-every-item-array-1dna3bz]

Use `for *element : my_list` to get a pointer to each array element and update it by dereferencing the pointer. [@reddit-2024-06-24-how-square-every-item-array-1dna3bz]

```jai
for *element : my_list {
    val := <<element;
    <<element = val * val;
}
```

## Custom iterators

A `for` loop over a struct uses that struct’s custom iterator preamble, which supplies setup and validity-check code. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 0:29:34] [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 0:25:28]

The iterator determines the traversal order. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 2:37:19]

In nested loops, inner loop variables shadow same-named outer variables. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:54:40]

## For-expansion macros

For-expansions let a type define iteration without conventional iterator code. [@reddit-2023-02-10-transcript-december-2022-qa-j7yc84z]

A for-expansion macro receives the iterated type as its first parameter by value. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:29:06]

The compiler can find for-expansion macros by pointer and automatically dereference the value when needed. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:29:12]

For-expansion macros can provide iteration over a hash table. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:24:40]
