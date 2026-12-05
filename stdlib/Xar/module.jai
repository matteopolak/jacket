// A growable array whose elements never move, so pointers to them stay valid while you add more.
//
// - [Xar] is the type; [xar_add] appends and [xar_reset] frees.
// - `array.count` counts, and `for` walks it in order.
// - [quick_sort] sorts it.
//
// ```jai
// array: Xar(int, 2, 8);
// first := xar_add(*array, 10);
// for 1..20 xar_add(*array, it * 10);
//
// assert(array.count == 21 && first.* == 10);
// for array if it_index == 5 assert(it == 50);
// xar_reset(*array);
// ```

#load "xar.jai";

#scope_file
