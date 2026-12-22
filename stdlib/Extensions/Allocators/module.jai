// Allocators for memory you size yourself: per-frame arenas, a stack, a constant-time general allocator, pools for game
// objects, an offset allocator for GPU buffers, mimalloc and rpmalloc 2.0.
//
// - `Frame_Arena` and `Double_Frame_Arena` hand out a fixed block by bumping a cursor, and `reset` rewinds it, so data
//   that lives for one frame of a loop costs a pointer move. A double arena keeps the previous frame's data valid for the
//   whole current frame.
// - `Stack_Allocator` is last in, first out: `mark` and `rewind` free everything allocated since a point in one step.
// - `Tlsf` is a two-level segregated fit allocator over pools you give it: allocation and `free` take constant time,
//   whatever the pool holds, and it never calls the system after setup.
// - `Object_Pool(T)` is a fixed number of same-size slots on a free list: allocating and freeing a slot take constant time,
//   nothing fragments, and an object keeps its address. Its `as_allocator` serves one size class to `context.allocator`.
// - `Handle_Pool(T)` keeps items next to each other and refers to them with `Handle(T)`s instead of pointers. A handle to
//   a released item is rejected rather than dangling, and a slot is retired before its generation count could wrap.
// - `Offset_Allocator` divides a range such as a GPU buffer into aligned sub-ranges and returns offsets. Its bookkeeping
//   is a separate table, so the range itself can be memory the CPU can not address.
// - `mimalloc_allocator` is the mimalloc C library as a `context.allocator` (macOS and Linux only), and `make_heap`
//   creates a private heap that one `free` releases.
// - `rpmalloc2_allocator` is the rpmalloc 2.0 C library as a `context.allocator` on Linux, macOS and Windows, and an
//   `Rpmalloc2_Heap` is a private heap that one `free` releases. It is not the `rpmalloc` module, which binds the older,
//   patched 1.4 behind `Default_Allocator`; a program can use both.
//
// Keep `Default_Allocator`, what `context.allocator` starts as, unless a measurement of your program says otherwise. Of
// the two libraries here, choose rpmalloc 2.0 when you need Windows or the current rpmalloc, and mimalloc when its
// options and `collect` matter or address space is limited, since rpmalloc 2.0 reserves it 256 MiB at a time.
//
// All but mimalloc and rpmalloc 2.0 have a fixed capacity: when it is used up, allocation returns null (a null handle, or false, for the
// pool of handles and the offset allocator). None locks, except a `Tlsf` made with `thread_safe`: use one allocator per
// thread. Each is set up with `init` (memory from a backing allocator) or `init_in_memory` (memory you own), reads back
// its use with `statistics`, and, where it hands out memory, is given to `context.allocator` with `as_allocator`.
// `free` gives back what `init` took.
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
//
// ```jai
// #import "Extensions/Allocators";
//
// Particle :: struct {
//     x, y: float32;
//     life := 1.0;
// }
//
// particles: Object_Pool(Particle);
// assert(init(*particles, 10000));
// defer free(*particles);
//
// spark := allocate(*particles); // set to the defaults, or null when all 10000 are in use
// assert(spark != null && spark.life == 1.0);
// free(*particles, spark);
// ```
//
// ```jai
// #import "Extensions/Allocators";
//
// enemies: Handle_Pool(s32);
// assert(init(*enemies, 256));
// defer free(*enemies);
//
// boss, _ := add(*enemies, 100); // keep the handle, not a pointer
// release(*enemies, boss);
// assert(get(*enemies, boss) == null); // stale, not dangling
// ```
//
// ```jai
// #import "Extensions/Allocators";
//
// vertices: Offset_Allocator;
// assert(init(*vertices, 16 * 1024 * 1024)); // a 16 MiB buffer on the GPU
// defer free(*vertices);
//
// mesh, ok := allocate(*vertices, 4096, 256);
// assert(ok && mesh.offset % 256 == 0); // upload the data at `mesh.offset`
// free(*vertices, mesh);
// ```

#scope_file
#import "Basic";

#load "frame-arena.jai";
#load "stack-allocator.jai";
#load "tlsf.jai";
#load "object-pool.jai";
#load "handle-pool.jai";
#load "offset-allocator.jai";
#load "mimalloc.jai";
#load "rpmalloc2.jai";
