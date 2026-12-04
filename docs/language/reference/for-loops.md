# for loops and for_expansion

The `for` statement over ranges, arrays and custom iterators, and the `for_expansion` macros that define how a type is iterated.

## Array iteration

Use `for item: collection` to iterate over a collection. [@jblow-talks-3, 1:32:29]

A named iterator can also be written as `for foo: VALUES { ... }`. [@hn-15]

In `for val, i : my_list`, `val` is a copy of the array element, so update the array through `my_list[i]`. [@reddit-110]

Use `for *element : my_list` to get a pointer to each array element and update it by dereferencing the pointer. [@reddit-110]

```jai
for *element : my_list {
    val := <<element;
    <<element = val * val;
}
```

## Custom iterators

A `for` loop over a struct uses that struct’s custom iterator preamble, which supplies setup and validity-check code. [@stream-archives-51, 0:29:34] [@stream-archives-51, 0:25:28]

The iterator determines the traversal order. [@stream-archives-82, 2:37:19]

In nested loops, inner loop variables shadow same-named outer variables. [@stream-archives-82, 1:54:40]

## For-expansion macros

For-expansions let a type define iteration without conventional iterator code. [@reddit-32]

A for-expansion macro receives the iterated type as its first parameter by value. [@community-videos-5, 0:29:06]

The compiler can find for-expansion macros by pointer and automatically dereference the value when needed. [@community-videos-5, 0:29:12]

For-expansion macros can provide iteration over a hash table. [@stream-archives-82, 1:24:40]
