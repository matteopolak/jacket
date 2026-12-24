// test: skip_on(.WASM, reason = "rpmalloc has no wasm build")
// `.DESTROY_HEAP` frees what is still allocated from the heap. rpmalloc reuses the released heap for the next one, which
// must not still hold the old blocks.
// Ours: destroying a heap frees its live blocks
#import "Basic";
R :: #import "rpmalloc";

main :: () {
    proc := R.rpmalloc_allocator_proc;

    proc(.STARTUP, 0, 0, null, null);

    first := proc(.CREATE_HEAP, 0, 0, null, null);
    small := proc(.ALLOCATE, 100, 0, null, first);
    huge := proc(.ALLOCATE, 8 * 1024 * 1024, 0, null, first);

    assert(small != null && huge != null);
    proc(.DESTROY_HEAP, 0, 0, null, first);

    second := proc(.CREATE_HEAP, 0, 0, null, null);

    print("small kept: %\n", proc(.IS_THIS_YOURS, 0, 0, small, second) != null);
    print("huge kept: %\n", proc(.IS_THIS_YOURS, 0, 0, huge, second) != null);
    proc(.DESTROY_HEAP, 0, 0, null, second);

    proc(.SHUTDOWN, 0, 0, null, null);
}

//= stdout
//| small kept: false
//| huge kept: false
