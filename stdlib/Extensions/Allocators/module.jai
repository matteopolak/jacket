// Allocators for memory you size yourself: per-frame arenas, a stack, a constant-time general allocator, and mimalloc.
//
// - `Frame_Arena` and `Double_Frame_Arena` hand out a fixed block by bumping a cursor, and `reset` rewinds it, so data
//   that lives for one frame of a loop costs a pointer move. A double arena keeps the previous frame's data valid for the
//   whole current frame.
// - `Stack_Allocator` is last in, first out: `mark` and `rewind` free everything allocated since a point in one step.
// - `Tlsf` is a two-level segregated fit allocator over pools you give it: allocation and `free` take constant time,
//   whatever the pool holds, and it never calls the system after setup.
// - `mimalloc_allocator` is the mimalloc C library as a `context.allocator` (macOS and Linux only), and `make_heap`
//   creates a private heap that one `free` releases.
//
// The first three have a fixed capacity: when it is used up, allocation returns null. None locks, except a `Tlsf` made
// with `thread_safe`: use one arena or stack per thread. Each is set up with `init` (memory from a backing allocator) or
// `init_in_memory` (memory you own), reads back its use with `statistics`, and is handed to `context.allocator` with
// `as_allocator`. `free` gives back what `init` took.
//
// ```jai
// #import "Extensions/Allocators";
//
// arena: Frame_Arena;
// assert(init(*arena, 64 * 1024));
// defer free(*arena);
//
// for frame: 0..2 {
//     context.allocator = as_allocator(*arena);
//     names: [..] string;
//     array_add(*names, "scratch");
//     assert(names.count == 1);
//     reset(*arena); // frees everything this frame allocated
// }
// ```
//
// ```jai
// #import "Extensions/Allocators";
//
// tlsf: Tlsf;
// assert(init(*tlsf, 1024 * 1024));
// defer free(*tlsf);
//
// context.allocator = as_allocator(*tlsf);
// numbers := NewArray(100, int);
// assert(numbers.count == 100);
// array_free(numbers);
// ```

#scope_file
#import "Basic";

#load "frame-arena.jai";
#load "stack-allocator.jai";
#load "tlsf.jai";
#load "mimalloc.jai";
