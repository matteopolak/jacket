// test: skip_on(.WASM, reason = "rpmalloc has no wasm build")
// The cost of an operation must not grow with the square of the live spans, or, for a program that never asked for a
// heap record, with their number at all. Each 40000-byte block here holds a span of its own, so a cost that does grow
// runs into the test's time limit.
// Ours: operation cost with many live spans
#import "Basic";
R :: #import "rpmalloc";

LIVE :: 4000;

main :: () {
    proc := R.rpmalloc_allocator_proc;

    proc(.STARTUP, 0, 0, null, null);
    churn(null, 200000);

    heap := proc(.CREATE_HEAP, 0, 0, null, null);

    churn(heap, 500);
    proc(.DESTROY_HEAP, 0, 0, null, heap);
    proc(.SHUTDOWN, 0, 0, null, null);
    print("ok\n");
}

churn :: (heap: *void, pairs: int) {
    proc := R.rpmalloc_allocator_proc;
    blocks: [LIVE] *void;

    for *blocks it.* = proc(.ALLOCATE, 40000, 0, null, heap);

    for 1..pairs {
        small := proc(.ALLOCATE, 32, 0, null, heap);

        assert(small != null);
        proc(.FREE, 0, 0, small, heap);
    }

    assert(proc(.IS_THIS_YOURS, 0, 0, blocks[0], heap) != null || !heap);

    for blocks proc(.FREE, 0, 0, it, heap);
}

//= stdout
//| ok
