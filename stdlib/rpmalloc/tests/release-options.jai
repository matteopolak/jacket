// test: only(.LINUX,.MACOS,.WINDOWS)
// The statistics and each kind of check can be turned off alone or together, as a release build does.
#import "Basic";
None :: #import "rpmalloc"(ENABLE_STATISTICS = false, ENABLE_ASSERTS = false, ENABLE_VALIDATE_ARGS = false, LINUX_FREE_ADVICE = .FREE);
Asserts :: #import "rpmalloc"(ENABLE_STATISTICS = false, ENABLE_VALIDATE_ARGS = false);
Validated :: #import "rpmalloc"(ENABLE_STATISTICS = false, ENABLE_ASSERTS = false);

allocate_and_free :: ($allocator_proc: Allocator_Proc) {
    allocator_proc(.STARTUP, 0, 0, null, null);
    defer allocator_proc(.SHUTDOWN, 0, 0, null, null);

    allocator := Allocator.{ allocator_proc, null };
    names: [..] string;
    names.allocator = allocator;

    for 1..1000 array_add(*names, "goblin");

    assert(names.count == 1000 && names[999] == "goblin");
    array_free(names);

    block := alloc(4096,, allocator);

    memset(block, 1, 4096);
    assert(<<cast(*u8) (block + 4095) == 1);
    free(block,, allocator);
}

main :: () {
    allocate_and_free(None.rpmalloc_allocator_proc);
    allocate_and_free(Asserts.rpmalloc_allocator_proc);
    allocate_and_free(Validated.rpmalloc_allocator_proc);
}
// Ours: which combinations of the options have a compiled library.
//= exit 0
