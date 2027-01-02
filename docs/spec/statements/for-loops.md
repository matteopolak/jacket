# for loops

A `for` loop visits the integers of a range, the elements of an array or whatever a type's `for_expansion` macro produces.

[`for_expansion` and iterator macros](for-expansion.md) define how a type is iterated.

## Loop form

A `for` loop header may be written without parentheses. The body may be written with or without braces, and it has a scope of its own either way.[1][2]

## Ranges

### Range form

A range is written as `start..end` with integer bounds, and the loop visits every integer from `start` to `end`, both included. The bounds may be expressions and may be named constants, as in `for i: 0..7`. A loop from an enum's lowest member to its highest visits every integer value between them, including values that no member has.[3][4][5][6][7][8]

Both bounds are counted in one integer type. A bound without a type of its own, such as a literal, takes the type of the other, so `for cast(u16) 3..5` and `for 3..cast(u16) 5` both count in `u16`, and a literal that the type cannot hold is an error. Two literals count in `s64`.

### Evaluation

The right-hand side of a range is evaluated once, before the first pass. A range loop ends correctly when an endpoint is the largest or smallest value of the loop variable's type.[9][10]

## Loop variables

The loop variable can be assigned: a range loop's variable is its counter, so the next pass continues from the new value, as a loop that steps past an item it has already read relies on. An inner loop's variable hides a same-named variable of an enclosing loop, as ordinary inner declarations do. An enclosing loop's iterator remains accessible inside a nested loop unless a name shadows it.[11][12][13]

## Collections

A `for` loop over an array or collection takes the form `for item: collection`, and `item` is bound to each element in turn. In `for value, index: collection`, the second name is bound to the element's index.[14][15][16][17]

### Iterating by value

Iterating by value binds a copy of each element, so assigning to that name does not change the array, and when the element is a large value such as a struct the compiler rejects the assignment. The array is changed through the index instead, as here, where each element of `my_list` is squared.[18][19][20]

```jai
for val, i : my_list {
    my_list[i] = val * val;
}
```

### Iterating by pointer

Writing `*` before the element name binds a pointer to each element, and the element is changed by dereferencing that pointer. Removing an element while iterating by pointer can leave the pointer referring to a different element. The example reads each element through the pointer and stores its square back.[18][21][22]

```jai
for *element : my_list {
    val := element.*;
    element.* = val * val;
}
```

### Filtering

An `if` condition may follow the iterated collection in the loop header, and only elements for which the condition holds are visited. The example visits the names in `current_set.level_names` that equal `level`.[23]

```jai
for name: current_set.level_names if name == level {
```

## Custom iteration

### Expansion

A `for` loop over a type that is not a range or an array invokes that type's `for_expansion` macro instead of calling separate procedures to make, read and advance an iterator. The macro places the loop body with `#insert body;`.[24][25][26]

### Names and direction

`it` is the current element and `it_index` its index unless the loop names them, and an expansion provides both. `for < i: 0..7` iterates backward, and a custom expansion decides what `<` means for its type.[27][28][29][30]

### Control flow

In a custom expansion, `break` and `continue` in the loop body act on the loops inside the macro unless the `#insert` replaces them.[31][32] [Loop controls](for-expansion.md#loop-controls) describes these and `remove`.

## Limits

The header has no step clause, and it does not take the three clauses of a C `for` header.[33][34]

[1]: @jblow-stream-2021-08-26-juicing-2 3:39:12
[2]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-d3gieebkau 0:37:09
[3]: @jblow-2023-05-09-improving-invaders 2:34:57
[4]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 2:30:26
[5]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:51:10
[6]: @jblow-stream-2025-10-30-late-night-small-amount-programming 1:15:44
[7]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 1:40:08
[8]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja 5:20:06
[9]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:10:29
[10]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 4:14:41
[11]: @rluba/jai-csv module.jai:142
[12]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:54:40
[13]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:26:41
[14]: @jblow-2023-05-15-treemap-viewer-part-3 1:32:29
[15]: @jblow-stream-2025-04-19-ball-passing 1:10:54
[16]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:25:20
[17]: @jblow-stream-2025-10-30-late-night-small-amount-programming 0:35:17
[18]: @reddit-2024-06-24-how-square-every-item-array-1dna3bz
[19]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:04:50
[20]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:42:51
[21]: @valigo-2025-11-10-opengl-bindings-from-scratch-jai 3:24:38
[22]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:05:08
[23]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 1:15:19
[24]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:03:53
[25]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:54:00
[26]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:10:03
[27]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368950
[28]: @jblow-stream-2019-09-04-compiler-pro-gramming 2:40:06
[29]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:37:19
[30]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:37:12
[31]: @karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live 3:12:15
[32]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 7:36:01
[33]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:40:43
[34]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:53:25
