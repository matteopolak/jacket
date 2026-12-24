// test: skip_on(.X64, reason = "x64's Default_Allocator has heaps") should_fail("Default_Allocator has no heaps")
// Ours: `create_heap` on a target whose default allocator is the C runtime's says that it has no heaps.
#import "Basic";

main :: () {
    heap := create_heap(context.default_allocator);

    print("made %\n", heap);
}

//= stdout
