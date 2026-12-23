# Arrays and slices

Fixed, resizable and dynamic arrays, slices, bucket arrays and bounds checking.

## Fixed-size arrays

A fixed-size array type has its length between square brackets ahead of the element type, and the length must be known at compile time. The count is part of the type, so it is not stored with the elements. The declaration below declares a fixed-size array of eight elements.[1][2][3][4]

```jai
splashes: [8] Turbulence_Splash;
```

## Array kinds and type identity

There are three kinds of array type: fixed-size (`[8] T`), resizable (`[..] T`) and view (`[] T`). Two fixed-size array types are the same only when their element types and lengths match. A multidimensional array occupies a single block of memory.[5][6][7][8]

## Array count and truth value

The count of an array has type `s64`. An array used as an `if` or `while` condition is true when its count is nonzero, so an empty array is false.[9][10]

## Dynamically sized and unsized arrays

Writing `[..]` before an element type produces a resizable array, and writing `[]` produces a view, whose length is not part of its type. A view is a struct holding a count and a pointer to the data, so reading an element goes through one level of indirection. The declaration below declares a resizable array of `Single_Move` values.[11][12][13][14][15]

```jai
single_moves: [..] Single_Move;
```

A procedure parameter can use `[..]` as well, including behind a pointer. The declaration below shows a parameter that takes a pointer to a dynamically sized array, with `null` as its default.[16]

```jai
dragon_segments: *[..] Dragon_Segment = null
```

## Dynamic arrays

Resizable arrays are built into the language rather than supplied by a library. A resizable array stores its count, data pointer, capacity (`allocated`) and allocator.[17][18]

An array with no allocator takes the context allocator the first time it allocates, and keeps it, so later operations under another context use the same one. Its memory is not released automatically: call `array_free`, or allocate it from temporary storage.[19][20][21][22]

Adding elements can reallocate the data and move the elements, so earlier element pointers may no longer be valid.[23][24]

## Array views and slices

A variable of type `[] int` can be initialized from an array literal, giving a view of the literal's storage. The declaration below views a literal of five integers.[25][26]

```jai
numbers: [] int = .[1, 3, 5, 7, 9];
```

A resizable or fixed-size array converts to a view automatically, so it can be passed to any procedure that accepts one.[27][28]

## Subscripting

The subscript operator `[]` reads or writes an element, and the result has the element type of the array. The subscripted value is on the left and the index inside the brackets.[29][30]

A pointer, such as the `data` of a string, can be subscripted too: the index counts elements from the pointer. The index must be an integer. Subscripting a value that is not an array, string or pointer is an error, as below.[31][32][33][34]

```jai
x := 5;
x[0] = 1;  // error: only arrays, strings and pointers can be indexed
```

## Constant indexing

A constant index into a constant array gives the element itself, which the compiler substitutes during type checking.[35][36]

## Value semantics

Assigning a fixed-size array copies its elements. A procedure cannot assign to the elements of a fixed-size array parameter. A fixed-size array passed to a view parameter is not copied: the view reads and writes the caller's elements.[37][38][39]

## Bucket arrays

The `Bucket_Array` module stores items in fixed-size buckets that are allocated one at a time, so element pointers stay valid while items are added. `Bucket_Array(T, 20)` holds 20 items in each bucket, and a bucket never grows.[40][41]

A new item goes into a bucket that has a free slot, at that bucket's lowest free slot, and a full bucket leaves the list of buckets with room. When every bucket is full, a new one is allocated. The allocator is the context's unless the array's `allocator` field is set first.[42][43][44][45]

## Relative arrays

Relative pointer types were removed from the language.[46] The `Relative_Pointers` module provides relative pointers and strings. The removed relative modifier could not be applied to a fixed-size or resizable array, since there is no suitable pointer to replace, while array views had relative forms.[47][48][49][50][51]

## Bounds checking

Bounds checking is on by default, on all platforms. A constant index outside a fixed-size array is a compile-time error. Otherwise an index outside the array stops the program at run time.[52][53][54][55][56]

The checks can be disabled, or made to report a fatal error.[57]

The `#no_abc` directive switches off array bounds checking. Its scope is either a single expression, placed ahead of a subscript, or a whole block. The effect is fixed by source position rather than at run time, so the directive adds no run-time cost.[58][59]

[1]: @jblow-stream-2024-10-05-vrholio 0:27:46
[2]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 4:43:33
[3]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-sfoqqpal0a4 0:45:53
[4]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 0:50:09
[5]: @jblow-stream-2019-01-29-gam-programmin-1 2:50:19
[6]: @jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private 0:21:30
[7]: @jblow-2018-05-29-wrong-turn-part-1 0:30:45
[8]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 2:00:53
[9]: @reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7
[10]: @valigo-2026-06-16-power-simplicity-jai 0:26:40
[11]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37369342
[12]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:46:31
[13]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:46:50
[14]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:46:57
[15]: @jblow-2020-04-13-discussion-puzzle-game-movement-systems-sean 2:18:50
[16]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 1:59:26
[17]: @absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans 0:03:55
[18]: @valigo-2026-06-16-power-simplicity-jai 0:25:21
[19]: @jblow-stream-2019-01-29-compiler-programming-better-procedure-calls-2 1:25:34
[20]: @janpaul123-2021-02-10-jp-plays-jai-twitch-stream-2020 1:51:12
[21]: @judah-2025-05-13-jai-sessions-json-parser-from-scratch 0:35:14
[22]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:56:51
[23]: @jblow-stream-2020-06-22-programming-player-turning-transaction-system-2 0:27:45
[24]: @jblow-stream-2023-01-31-double-tap-ez-clap 1:51:54
[25]: @valigo-2025-10-27-native-desktop-programming-immediate-mode-ui 1:20:37
[26]: @reddit-2024-06-17-question-about-code-from-way-jai-l92vso5
[27]: @karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live 2:12:30
[28]: @tsoding-daily-2021-05-23-when-ui-library-bad-offline-stream 0:15:26
[29]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:43:52
[30]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 0:53:26
[31]: @reddit-2022-10-21-syntax-proposal-dereferencing-i-know-it6ktvp
[32]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 9:15:58
[33]: @jblow-stream-2021-03-21-compiler-programming 4:12:26
[34]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:20:26
[35]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:38
[36]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:52
[37]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 2:27:14
[38]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:08:51
[39]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:05:18
[40]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 0:21:11
[41]: @jblow-stream-2020-01-07-chill-game-programming 1:53:47
[42]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:23:17
[43]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:23:24
[44]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:23:33
[45]: @jblow-stream-2020-01-07-chill-game-programming 1:55:51
[46]: @jblow-stream-2025-03-17-documentholio 1:39:44
[47]: @jblow-stream-2022-01-10-delivering-value-people 1:53:42
[48]: @jblow-stream-2022-01-10-delivering-value-people 2:05:14
[49]: @jblow-stream-2022-01-10-delivering-value-people 1:52:30
[50]: @jblow-stream-2022-01-10-delivering-value-people 1:50:50
[51]: @jblow-stream-2022-01-10-delivering-value-people 0:25:04
[52]: @reddit-2026-03-13-how-would-you-describe-compare-jais-oa53wm4
[53]: @jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast 0:00:30
[54]: @jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby 1:32:03
[55]: @jblow-stream-2020-12-04-compiler-programming-attacc-bacc-end 3:14:03
[56]: @jblow-stream-2020-12-04-compiler-programming-attacc-bacc-end 3:14:10
[57]: @jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features 2:04:14
[58]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 0:06:07
[59]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 0:12:08
