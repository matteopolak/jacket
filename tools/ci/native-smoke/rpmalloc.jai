#import "Basic";
R :: #import "rpmalloc"(USE_RAW = true);

main :: () {
    R.rpmalloc_allocator_proc(.STARTUP, 0, 0, null, null);
    p := R.rpmalloc_allocator_proc(.ALLOCATE, 4096, 0, null, null);

    assert(p != null);
    R.rpmalloc_allocator_proc(.FREE, 0, 0, p, null);
    R.rpmalloc_allocator_proc(.SHUTDOWN, 0, 0, null, null);
    print("ok\n");
}
