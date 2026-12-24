// A general-purpose allocator for programs that allocate from many threads, with per-thread caches and separate heaps.
//
// Use [rpmalloc_allocator_proc] as the `Allocator` procedure: its `.STARTUP` and `.SHUTDOWN` modes set the allocator up and
// tear it down, and `.THREAD_START` and `.THREAD_STOP` do the same for each thread. [rpaligned_alloc] and [rpfree] allocate and
// free directly. [heap_acquire] gives a separate heap that [heap_free_all] empties in one call.
//
// Every import with the same module parameters shares one allocator, and imports with different parameters get separate
// ones. The parameters turn on statistics, the caches and argument checks; with `USE_RAW := true` the allocator keeps the
// C types.

#module_parameters(
    // Keeps freed spans in a cache for each thread.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48]
    ENABLE_THREAD_CACHE := true,
    // Keeps freed spans in a cache that threads share. Needs the thread cache.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48]
    ENABLE_GLOBAL_CACHE := true,
    // Counts allocations and mapped memory.
    // Sources: [@orangelightning219/jai_parser, tests/import_with_arguments.jai:3], [@petengine/petengine, source/common/module.jai:101]
    ENABLE_STATISTICS := true,
    // Checks the allocator's internal invariants.
    // Sources: [@orangelightning219/jai_parser, tests/import_with_arguments.jai:2], [@petengine/petengine, source/common/module.jai:102]
    ENABLE_ASSERTS := true,
    // Checks the arguments of its procedures.
    // Sources: [@petengine/petengine, source/common/module.jai:103]
    ENABLE_VALIDATE_ARGS := true,
    // The advice given to Linux when pages are freed.
    // Sources: [@petengine/petengine, source/common/module.jai:104]
    LINUX_FREE_ADVICE: enum {
        DONTNEED;
        FREE;
    } = .DONTNEED,
    // Lets the allocator be configured when it is initialized.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48], [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    CONFIGURABLE := false,
    // Sizes each thread's cache from how the thread allocates. Needs the thread cache.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48], [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    ENABLE_ADAPTIVE_THREAD_CACHE := false,
    // Asks Linux for transparent huge pages.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48], [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    LINUX_HUGE_PAGES := false,
    // Binds the C interface with `size_t` and the C types as the header writes them, not `s64`.
    // Sources: [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    USE_RAW := false,
    // Never returns memory to the OS. Needs the global and unlimited caches.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48], [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    DISABLE_UNMAP := false,
    // Lets the caches grow without a limit. Needs the global cache.
    // Sources: [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:19:48], [@jblow-stream-2023-09-03-short-compiler-stream, 0:25:56]
    ENABLE_UNLIMITED_CACHE := false
)();

#if LINUX_FREE_ADVICE == .FREE {
    Engine :: #import "internal/rpmalloc-engine"(
        ENABLE_THREAD_CACHE = ENABLE_THREAD_CACHE,
        ENABLE_GLOBAL_CACHE = ENABLE_GLOBAL_CACHE,
        ENABLE_STATISTICS = ENABLE_STATISTICS,
        ENABLE_ASSERTS = ENABLE_ASSERTS,
        ENABLE_VALIDATE_ARGS = ENABLE_VALIDATE_ARGS,
        LINUX_FREE_ADVICE = .FREE,
        CONFIGURABLE = CONFIGURABLE,
        ENABLE_ADAPTIVE_THREAD_CACHE = ENABLE_ADAPTIVE_THREAD_CACHE,
        LINUX_HUGE_PAGES = LINUX_HUGE_PAGES,
        USE_RAW = USE_RAW,
        DISABLE_UNMAP = DISABLE_UNMAP,
        ENABLE_UNLIMITED_CACHE = ENABLE_UNLIMITED_CACHE
    );
} else {
    Engine :: #import "internal/rpmalloc-engine"(
        ENABLE_THREAD_CACHE = ENABLE_THREAD_CACHE,
        ENABLE_GLOBAL_CACHE = ENABLE_GLOBAL_CACHE,
        ENABLE_STATISTICS = ENABLE_STATISTICS,
        ENABLE_ASSERTS = ENABLE_ASSERTS,
        ENABLE_VALIDATE_ARGS = ENABLE_VALIDATE_ARGS,
        LINUX_FREE_ADVICE = .DONTNEED,
        CONFIGURABLE = CONFIGURABLE,
        ENABLE_ADAPTIVE_THREAD_CACHE = ENABLE_ADAPTIVE_THREAD_CACHE,
        LINUX_HUGE_PAGES = LINUX_HUGE_PAGES,
        USE_RAW = USE_RAW,
        DISABLE_UNMAP = DISABLE_UNMAP,
        ENABLE_UNLIMITED_CACHE = ENABLE_UNLIMITED_CACHE
    );
}

Build :: #import "internal/bindings/rpmalloc-build";

// The allocator procedure, for an `Allocator`. Handles every `Allocator_Mode`.
//
// - `.STARTUP` and `.SHUTDOWN` set the allocator up and shut it down; `.THREAD_START` and `.THREAD_STOP` prepare and finish the calling thread when the allocator is set up.
// - `.ALLOCATE` and `.RESIZE` return null when `requested_size` is negative or the allocator is not set up. `.FREE` ignores a null pointer.
// - A non-null `allocator_data` selects the heap that `.CREATE_HEAP` returned. `.IS_THIS_YOURS` asks whether `old_memory` belongs to the selected heap, or to the calling thread's heap when none is selected.
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:08:03]
rpmalloc_allocator_proc :: Engine.rpmalloc_allocator_proc;

// Frees the block at `ptr`, which the allocator returned. Does nothing when `ptr` is null.
// Sources: [@petengine/petengine, source/common/arena.jai:44], [@petengine/petengine, source/common/thread.jai:190]
rpfree :: Engine.rpfree;

// Returns a block of `size` bytes aligned to `alignment`, or null when the request is invalid or the allocation fails.
// Sources: [@petengine/petengine, source/common/arena.jai:20], [@petengine/petengine, source/common/thread.jai:187]
rpaligned_alloc :: Engine.rpaligned_alloc;

// Returns the usable size in bytes of the block at `ptr`.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:33:55]
usable_size :: Engine.usable_size;

// The allocator's heap record. Heap procedures take and return `*Heap` handles; the fields are allocator state and are not meant to be written.
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:09:33]
Heap :: Engine.Heap;

#if !USE_RAW || Build.FIRST_CLASS_HEAPS {
    // Returns a new heap, or null when the allocator is not set up or no heap can be created.
    //
    // Free it with [heap_release]. A heap must not be used from two threads at once or from inside one of its own operations; either aborts the program.
    // Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:09:33]
    heap_acquire :: Engine.heap_acquire;

    // Releases `heap`, which [heap_acquire] returned. The handle must not be used afterwards.
    //
    // A null `heap` is ignored. A handle that is invalid or already released aborts the program.
    // Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:09:33]
    heap_release :: Engine.heap_release;

    // Returns a block of at least `size` bytes from `heap`, or null when `heap` is null, `size` is negative or too large, or the allocation fails.
    // Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:12:08]
    heap_alloc :: Engine.heap_alloc;

    // Frees the block at `ptr`. `heap` is only checked to be a live handle (or null): the block returns to the heap it came from. Does nothing when `ptr` is null.
    // Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:58:21]
    heap_free :: Engine.heap_free;

    // Frees every block allocated from `heap`.
    // Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:33:52]
    heap_free_all :: Engine.heap_free_all;
}

#if !USE_RAW {
    // Returns whether `memory` lies in a span of `heap`'s current size-class lists or its large-block list. Returns false when `heap` is null.
    //
    // It is a range check: it does not show that `memory` starts a live block, and memory held in caches or reserves is not reported.
    // Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:13:09]
    heap_is_this_yours :: Engine.heap_is_this_yours;

    // Returns whether `memory` lies within `span`. Returns false when `span` is null.
    // Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:09:33], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:33:52]
    is_in_span :: Engine.is_in_span;
}

#if USE_RAW && Build.FIRST_CLASS_HEAPS {
    // Frees the block at `ptr` that belongs to `heap`. Does nothing when `ptr` is null.
    // Sources: [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:58:21]
    rpmalloc_heap_free :: Engine.rpmalloc_heap_free;
}
