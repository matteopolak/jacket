#if (OS == .LINUX || OS == .MACOS || OS == .WINDOWS) && (CPU == .X64 || CPU == .ARM64) {
    // rpmalloc 2.0 as a `context.allocator`: each thread allocates from its own heap without locking and may free any
    // block. A thread's heap is set up at its first allocation and handed back when the thread exits.
    //
    // ```jai,only(linux, macos, windows)
    // context.allocator = rpmalloc2_allocator;
    // block := alloc(64);
    // assert(rpmalloc2_usable_size(block) >= 64);
    // free(block);
    // ```
    rpmalloc2_allocator :: Allocator.{ rpmalloc2_proc, null };

    // A private heap: `free` releases every block allocated from it at once. Only the thread that called `init`
    // allocates from it; any thread frees or resizes its blocks through `rpmalloc2_allocator`. A block that such a resize
    // has to move leaves the heap: it is then an ordinary block, freed on its own. Its allocator holds the address of
    // this struct, so do not move or copy it while the heap is live. The heap outlives its thread: once that has exited, any
    // thread may `free` it.
    //
    // ```jai,only(linux, macos, windows)
    // heap: Rpmalloc2_Heap;
    // assert(init(*heap));
    // defer free(*heap);
    //
    // names: [..] string;
    // names.allocator = as_allocator(*heap);
    // array_add(*names, "goblin"); // released by `free(*heap)`, no `array_free` needed
    // ```
    Rpmalloc2_Heap :: struct {
        handle: *rpmalloc_heap_t;
        thread_index: u32;
    }

    // Sets up a heap for the calling thread. Returns false when the system has no memory for one.
    //
    // ```jai,only(linux, macos, windows)
    // heap: Rpmalloc2_Heap;
    // assert(init(*heap));
    // free(*heap);
    // ```
    init :: (heap: *Rpmalloc2_Heap) -> bool {
        assert(heap.handle == null, "init of a heap that is already set up");

        // Waits for another thread's first use of the library to finish, which the heap calls do not.
        rp2_rpmalloc_initialize(null);

        heap.handle = rp2_rpmalloc_heap_acquire();
        heap.thread_index = context.thread_index;

        return heap.handle != null;
    }

    // The heap as an `Allocator`, for `context.allocator`, `alloc(size,, allocator)` or an array's `allocator`.
    //
    // ```jai,only(linux, macos, windows)
    // heap: Rpmalloc2_Heap;
    // init(*heap);
    // block := alloc(32,, as_allocator(*heap));
    // assert(block != null);
    // free(*heap); // frees `block` too
    // ```
    as_allocator :: (heap: *Rpmalloc2_Heap) -> Allocator {
        assert(heap.handle != null, "as_allocator of a heap that is not set up");
        return .{ rpmalloc2_proc, heap };
    }

    // Releases every block of the heap, then the heap. Its pointers are invalid afterwards, and no other thread may
    // still be using it. A heap that is not set up is left alone.
    //
    // ```jai,only(linux, macos, windows)
    // heap: Rpmalloc2_Heap;
    // init(*heap);
    // alloc(32,, as_allocator(*heap));
    // alloc(4_000_000,, as_allocator(*heap));
    // free(*heap);
    // assert(heap.handle == null);
    // ```
    free :: (heap: *Rpmalloc2_Heap) {
        if heap.handle == null return;

        Debug_Context.allocator_released_everything(.{ rpmalloc2_proc, heap });
        rp2_rpmalloc_heap_free_all(heap.handle);
        rp2_rpmalloc_heap_release(heap.handle);
        heap.* = .{};
    }

    // Allocates `size` bytes aligned to `alignment`, a power of two below 256 KiB, from `heap` or from the calling
    // thread's own heap. Returns null when there is no memory. Free it with `free` through `rpmalloc2_allocator`.
    // Resizing keeps only the usual 16-byte alignment.
    //
    // ```jai,only(linux, macos, windows)
    // block := rpmalloc2_allocate_aligned(100, 4096);
    // assert((cast(u64) block & 4095) == 0);
    // free(block,, rpmalloc2_allocator);
    // ```
    rpmalloc2_allocate_aligned :: (size: s64, alignment: s64, heap: *Rpmalloc2_Heap = null) -> *void {
        assert(alignment > 0 && (alignment & (alignment - 1)) == 0 && alignment < RPMALLOC_MAX_ALIGNMENT, "invalid rpmalloc2 alignment");

        if size < 0 return null;

        if heap {
            check_owner(heap);
            return rp2_rpmalloc_heap_aligned_alloc(heap.handle, cast(u64) alignment, cast(u64) size);
        }

        return rp2_rpaligned_alloc(cast(u64) alignment, cast(u64) size);
    }

    // The number of bytes a block from this allocator or one of its heaps can hold, at least what was requested.
    //
    // ```jai,only(linux, macos, windows)
    // block := alloc(10,, rpmalloc2_allocator);
    // assert(rpmalloc2_usable_size(block) >= 10);
    // free(block,, rpmalloc2_allocator);
    // ```
    rpmalloc2_usable_size :: (block: *void) -> s64 {
        return cast(s64) rp2_rpmalloc_usable_size(block);
    }

    // What the library counts for the whole process. Sizes are in bytes.
    Rpmalloc2_Statistics :: struct {
        heaps: s64; // In use: one for each thread that has allocated and not exited, and one for each `Rpmalloc2_Heap`.
        mapped: s64; // Address space reserved from the system, which is far more than the memory in use.
        mapped_peak: s64;
        huge: s64; // Held by live blocks over 2 MiB.
        huge_peak: s64;
    }

    // Reads the process-wide counters. All are zero before the first allocation.
    //
    // ```jai,only(linux, macos, windows)
    // block := alloc(8_000_000,, rpmalloc2_allocator);
    // assert(rpmalloc2_statistics().huge >= 8_000_000);
    // free(block,, rpmalloc2_allocator);
    // ```
    rpmalloc2_statistics :: () -> Rpmalloc2_Statistics {
        counted: rpmalloc_global_statistics_t;

        rp2_rpmalloc_global_statistics(*counted);

        return .{
            heaps = cast(s64) counted.heap_count,
            mapped = cast(s64) counted.mapped,
            mapped_peak = cast(s64) counted.mapped_peak,
            huge = cast(s64) counted.huge_alloc,
            huge_peak = cast(s64) counted.huge_alloc_peak,
        };
    }

    // The `Allocator_Proc` of rpmalloc 2.0, behind `rpmalloc2_allocator` and `as_allocator` of a `Rpmalloc2_Heap`.
    // A negative size, or one the system can not provide, returns null and leaves the old block as it was.
    //
    // ```jai,only(linux, macos, windows)
    // block := rpmalloc2_proc(.ALLOCATE, 16, 0, null, null);
    // block = rpmalloc2_proc(.RESIZE, 64, 16, block, null);
    // rpmalloc2_proc(.FREE, 0, 0, block, null);
    // ```
    rpmalloc2_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
        heap := cast(*Rpmalloc2_Heap) allocator_data;

        if mode == .ALLOCATE {
            if requested_size < 0 return null;

            if heap {
                check_owner(heap);
                return rp2_rpmalloc_heap_alloc(heap.handle, cast(u64) requested_size);
            }

            return rp2_rpmalloc(cast(u64) requested_size);
        }

        if mode == .RESIZE {
            if requested_size < 0 return null;

            if heap {
                check_owner(heap);
                return rp2_rpmalloc_heap_realloc(heap.handle, old_memory, cast(u64) requested_size, 0);
            }

            return rp2_rprealloc(old_memory, cast(u64) requested_size);
        }

        if mode == .FREE {
            rp2_rpfree(old_memory); // Finds the block's own heap, whichever thread this is.
            return null;
        }

        if mode == .CAPS {
            if old_memory {
                (cast(*string) old_memory).* = RPMALLOC2_CAPS_VERSION_STRING;
            }

            return cast(*void) cast(u64) (Allocator_Caps.MULTIPLE_THREADS | .FREE | .ACTUALLY_RESIZE | .HINT_I_AM_A_GENERAL_HEAP_ALLOCATOR);
        }

        // STARTUP and THREAD_START need nothing: a thread's heap is set up when it first allocates. THREAD_STOP needs
        // nothing either: the library hands the heap back when the thread exits, after its last free.
        return null;
    }

    #scope_file

    RPMALLOC2_CAPS_VERSION_STRING :: "Extensions/Allocators.Rpmalloc2";

    check_owner :: (heap: *Rpmalloc2_Heap) {
        assert(heap.handle != null, "allocation from a freed Rpmalloc2_Heap");
        assert(heap.thread_index == context.thread_index, "only the thread that made an Rpmalloc2_Heap may allocate from it");
    }

    #import "Basic";
    Debug_Context :: #import "internal/basic-context";

    #import "internal/bindings/rpmalloc2";
}
