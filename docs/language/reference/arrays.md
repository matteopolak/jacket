# Arrays and slices

Fixed, resizable and dynamic arrays, slices, bucket arrays and bounds checking.

## Array types

Square brackets placed before an element type form an array type. [@jblow-stream-2026-06-25-delivering-value-people, 1:38:02] An array type is either static or dynamic. [@jblow-stream-2019-01-29-gam-programmin-1, 2:50:19] Array types are kept apart from polymorphic structs, and by default they are not polymorphic. [@jblow-2018-05-29-wrong-turn-part-1, 0:30:45] Each array type holds separate slots for a constructor, a destructor and an initializer. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:29:06]

## Array count

The count of an array has type `s64`. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7] An array used as an `if` condition is tested for a nonzero count. [@valigo-2026-06-16-power-simplicity-jai, 0:26:40]

## Fixed-size arrays

The count of a fixed-size array type is a compile-time value placed between square brackets ahead of the element type. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:43:33] The count may be a name, as in the declaration below. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:43:33]

```jai
character_info: [NUM_CHARACTERS] Character_Info;
```

The size of a fixed-size array is known, so no separate count is needed. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-sfoqqpal0a4, 0:45:53] Fixed arrays are type-compatible only when their lengths are equal. [@jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private, 0:21:30] Passing a fixed-size array straight into a procedure is not possible. [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:05:18] A multidimensional array lies in a single block of memory. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:00:53]

## Dynamically sized and unsized arrays

Writing `[..]` before an element type declares a dynamically sized array, as in the declaration below. [@jblow-2020-04-13-discussion-puzzle-game-movement-systems-sean, 2:18:50] [@jblow-stream-2024-10-05-vrholio, 0:25:04]

```jai
single_moves: [..] Single_Move;
```

An array parameter may use `[..]` to denote a dynamically sized array, as in the declaration below. [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 1:59:26]

```jai
dragon_segments: *[..] Dragon_Segment = null
```

A pair of empty brackets, `[]`, marks a type whose size is unknown. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:46:31] The declaration below has an unsized array of pointers. [@jblow-stream-2026-06-25-delivering-value-people, 1:38:02]

```jai
singles: [] *Move_Transaction.Single_Move;
```

The representation of an unsized array is a struct holding a reference to its data. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:46:50] Access through an unsized array involves an additional level of indirection. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:46:57]

## Dynamic arrays

A dynamic array stores its data, its count, its current capacity and its allocator. [@valigo-2026-06-16-power-simplicity-jai, 0:25:21] Adding elements can reallocate the data, so pointers to elements already in the array become invalid. [@jblow-stream-2020-06-22-programming-player-turning-transaction-system-2, 0:27:45] [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:12:30]

### Allocators

A dynamic array takes the context's allocator when it is created and keeps it. [@jblow-stream-2019-01-29-compiler-programming-better-procedure-calls-2, 1:25:34] Operations run under another context leave that allocator in place. [@janpaul123-2021-02-10-jp-plays-jai-twitch-stream-2020-lydpai40x54, 1:51:12] A dynamic array uses the context's allocator, which the context must supply, and normally its memory must be freed explicitly. [@judah-2025-05-13-jai-sessions-json-parser-from-scratch, 0:35:14] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:56:51]

## Array views

Jai has no built-in slice syntax, and it provides no dedicated form for building a view over a different range. [@jblow-2017-02-06-game-engine-programming-drop-down-console-dtu8jtguq3y, 2:09:49] [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 1:20:37] When an explicit `[]int` type is given and the initializer is an array literal, the variable can be a non-constant view over read-only memory. [@reddit-2024-06-17-question-about-code-from-way-jai-l92vso5] The declaration below shows such a variable. [@reddit-2024-06-17-question-about-code-from-way-jai-l92vso5]

```jai
numbers: []int = .[1, 3, 5, 7, 9];
```

A resizable array converts automatically to an array view, so it can be passed to a procedure that takes an array view. [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:12:30]

### Relative forms

Array views support relative forms. [@jblow-stream-2022-01-10-delivering-value-people, 1:50:50] A relative modifier has no application to a fixed array, since such an array has no storage for pointers. [@jblow-stream-2022-01-10-delivering-value-people, 1:53:42] [@jblow-stream-2022-01-10-delivering-value-people, 2:05:14] Relative arrays are marked with the designator used for other relative pointers. [@jblow-stream-2022-01-10-delivering-value-people, 0:25:04] Resizable arrays have no relative variant, and relative pointers are not supported for them. [@jblow-stream-2022-01-10-delivering-value-people, 2:05:14] [@jblow-stream-2022-01-10-delivering-value-people, 1:52:30]

## Value semantics

Assignment copies every element of an array, since arrays are value types. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 2:27:14] An array neither constructs nor destructs its elements on its own, so the programmer must handle element types with complicated destructors. [@jblow-stream-2019-09-04-game-development-do-list-infinity-minus, 1:02:48] For a global array that is not fixed-size, the data field is not constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

## Subscripting

A subscript written in square brackets yields a value of the element type. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:43:52] The parser treats a subscript as a binary operator: the subscripted value is its left operand and the index is its right operand. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 0:53:26] Before overload resolution takes place, the compiler verifies that a subscript is of integer type. [@jblow-stream-2021-03-21-compiler-programming, 4:12:26] Indexing an array invokes the operator function of the `[]` operator, which is overloaded for arrays. [@tsoding-daily-2023-08-08-wait-but-whos-debugging-debugger, 0:49:46] Square-bracket indexing is reserved for arrays, and it does not apply to pointers. [@reddit-2022-10-21-syntax-proposal-dereferencing-i-know-it6ktvp] Applying a subscript to a non-array is reported as a compile error. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 0:20:26]

The example below subscripts a non-array, which the compiler rejects. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 0:20:26]

```jai
prev_row :: [100] int; prev_row[0] = 1;
```

### Constant indices

A subscript with a constant index evaluates at compile time, during type inference, to the element value itself. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:38] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:52] Applying the address operator to a value obtained through constant indexing is an error if that value lacks an address. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:38:05]

## Bounds checking

Bounds checks are active by default. [@reddit-2026-03-13-how-would-you-describe-compare-jais-oa53wm4] The check is performed on all platforms. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 0:00:30] Bounds checks may be switched off, or they may be set to a fatal reporting mode. [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 2:04:14]

### Compile-time checks

When the length of an array is statically known, the compiler checks its subscripts and reports an out-of-bounds error for an index known to be invalid. [@jblow-stream-2019-01-29-compiler-work-yp3me4lzeik, 0:03:12] [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:32:03] An array literal whose element count is statically known can fail its bounds check at compile time. [@jblow-stream-2020-12-04-compiler-programming-attacc-bacc-end, 3:14:03]

### Runtime checks

Without a compile-time length, every access needs a runtime bounds check, and an out-of-bounds index fails at run time. [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:32:17] [@jblow-stream-2020-12-04-compiler-programming-attacc-bacc-end, 3:14:10] The compiler can explain a failed bounds check in detail with reference to source code. [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 4:06:05] Currently, user code cannot attach to the array bounds check system. [@jblow-stream-2022-07-11-bananas-resurrection, 3:11:06]

### Disabling checks

The `noArrayBoundsCheck` directive disables bounds checks, and it applies either to an expression placed before a subscript or to a block. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 0:06:07] Its scope is determined lexically, and it imposes no runtime cost. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 0:12:08]

## Bucket arrays

A bucket array allocates one bucket at a time, so pointers to its elements stay stable while the array is modified. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 0:21:11] A bucket array keeps two dynamic arrays of buckets: one lists all allocated buckets, and the other lists the buckets that still have space. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:23:01] Allocating an item selects the first bucket that has room and fills its first free slot. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:23:17] A bucket that becomes full is removed from the set of buckets with room. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:23:24] When no bucket has room, a new bucket is requested from the base allocator. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:23:33] Each bucket holds as many items as the array's capacity, and a bucket does not resize beyond that. [@jblow-stream-2020-01-07-chill-game-programming, 1:53:47] The default allocator is used unless other allocators are set for the bucket array. [@jblow-stream-2020-01-07-chill-game-programming, 1:55:51]

## NewArray

`NewArray` takes a named argument, `initialize`, which controls zero-initialisation. [@corpus-commits-2026-12-04-new-fix-sogocze-jai] Code that names the argument `initialized` does not compile. [@corpus-commits-2026-12-03-fix-simp-pass-newarrays-renamed-initialize-corruptmemory-jai]
