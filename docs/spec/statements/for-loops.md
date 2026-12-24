# for loops and for_expansion

The `for` statement over ranges, arrays and custom iterators, and the `for_expansion` macros that define how a type is iterated.

## Loop form

A `for` loop header may be written without parentheses. The body may be written with or without braces, and it has a scope of its own either way.[1][2]

## Ranges

### Range form

A range is written as `start..end` with integer bounds, and the loop iterates over the indices the range spans. The bounds may be expressions and may be named constants. A counted loop takes the form `for i: 0..7`. A loop running from an enum's lowest value to its highest value assumes that the enum's whole value space is filled.[3][4][5][6][7][8]

Both bounds are counted in one integer type. A bound without a type of its own, such as a literal, takes the type of the other, so `for cast(u16) 3..5` and `for 3..cast(u16) 5` both count in `u16`, and a literal that the type cannot hold is an error. Two literals count in `s64`.

### Evaluation

The right-hand side of a numeric range is evaluated a single time, ahead of the first pass. Numeric range loops do not loop endlessly when an endpoint sits at the largest or smallest value the loop variable's type can hold. For signed ranges, the loop tests the endpoint at its start.[9][10][11]

## Loop variables

The loop variable can be assigned: a range loop's variable is its counter, so the next pass continues from the new value, as a loop that steps past an item it has already read relies on. An inner loop's variable hides a same-named variable of an enclosing loop, as ordinary inner declarations do. An enclosing loop's iterator remains accessible inside a nested loop unless a name shadows it.[12][13][14]

## Collections

A `for` loop over an array or collection takes the form `for item: collection`, and `item` is bound to each element in turn. The form `for value, key: collection` binds a second name in the same way. Members of a `struct` can also be visited by a loop.[15][16][17][18][19]

### Iterating by value

Iterating by value binds a copy of each element, so changing that name does not alter the array, and without optimization the element is copied out of the array. The example squares each element of `my_list` by writing through `my_list[i]`.[20][21]

```jai
for val, i : my_list {
    my_list[i] = val * val;
}
```

### Iterating by pointer

Writing `*` before the element name binds a pointer to each element, and the element is changed by dereferencing that pointer. The `*` marker selects this form for arrays. Removing an element while iterating by pointer can leave the pointer referring to the wrong element. The example reads each element through the pointer and stores its square back.[20][22][23]

```jai
for *element : my_list {
    val := element.*;
    element.* = val * val;
}
```

### Filtering

An `if` condition may follow the iterated collection in the loop header, and only elements for which the condition holds are visited. The example visits the names in `current_set.level_names` that equal `level`.[24]

```jai
for name: current_set.level_names if name == level {
```

## Custom iterators

### Expansion

Iterating a non-primitive type with `for` uses a default iterator, and a custom iterator can be substituted for it. When a `for` loop iterates over a custom type, it invokes one macro in place of the `make iterator`, `get value` and `next` protocol. The expansion of a `for` loop places the loop body with `insert body`.[25][26][27][28]

### Names and direction

The name `it` denotes the current iterator object within a loop. The iterator names of a `for` statement can be provided by the iterator in use. Descending iteration over a custom iterator is governed by that iterator's own definition, and a `for` loop that uses `<` iterates backward.[29][30][31][32]

### Control flow

A `break` or `continue` used with an iterator can operate on parent scopes. When `break` and `continue` lack a specified behaviour, an insert inside an iterator can cause a compile-time error.[33][34]

## Limits and errors

The header takes no arbitrary clauses of the kind a C `for` header has, and it has no step clause. No iterator in the language distributes its work across threads automatically. The compiler rejects assignments to a large value iterator with an error.[35][36][37][38]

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
[11]: @jblow-stream-2021-03-24-making-gains 0:54:13
[12]: @rluba/jai-csv module.jai:142
[13]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:54:40
[14]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:26:41
[15]: @jblow-2023-05-15-treemap-viewer-part-3 1:32:29
[16]: @jblow-stream-2025-04-19-ball-passing 1:10:54
[17]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:25:20
[18]: @jblow-stream-2025-10-30-late-night-small-amount-programming 0:35:17
[19]: @reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew
[20]: @reddit-2024-06-24-how-square-every-item-array-1dna3bz
[21]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:04:50
[22]: @valigo-2025-11-10-opengl-bindings-from-scratch-jai 3:24:38
[23]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:05:08
[24]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 1:15:19
[25]: @jblow-stream-2020-07-23-programming-ocean-antics 0:15:35
[26]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:03:53
[27]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:54:00
[28]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:10:03
[29]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368950
[30]: @jblow-stream-2019-09-04-compiler-pro-gramming 2:40:06
[31]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:37:19
[32]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 2:37:12
[33]: @karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live 3:12:15
[34]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages 7:36:01
[35]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:40:43
[36]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:53:25
[37]: @jblow-stream-2022-11-22-rewriting-group-handling-editor 0:44:08
[38]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:42:51
