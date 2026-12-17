// test: skip_on(.WASM, reason = "rpmalloc has no wasm build")
// The procedures the module exports run through the allocator procedure's startup and shutdown modes.
#import "Basic";
R :: #import "rpmalloc";

main :: () {
    allocator := Allocator.{ R.rpmalloc_allocator_proc, null };

    allocator.proc(.STARTUP, 0, 0, null, null);

    heap := R.heap_acquire();

    block := R.heap_alloc(heap, 32);

    assert(block != null);
    assert(R.heap_is_this_yours(heap, block));
    R.heap_free(heap, block);
    R.heap_alloc(heap, 64);
    R.heap_free_all(heap);
    R.heap_release(heap);

    aligned := R.rpaligned_alloc(64, 100);

    assert(cast(u64) aligned % 64 == 0);
    assert(R.usable_size(aligned) >= 100);
    R.rpfree(aligned);

    allocator.proc(.SHUTDOWN, 0, 0, null, null);
    print("ok\n");
}

// Cites: [@jblow-stream-2023-12-18-game-n-compiler, 1:12:08], [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:58:21], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:33:52]
//= stdout
//| ok
