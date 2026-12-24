// Ours: marking an address the memory debugger does not track changes nothing.
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, ENABLE_ASSERT = false, VISUALIZE_MEMORY_DEBUGGER = false);

main :: () {
    value: int;
    kept := D.alloc(16);

    D.this_allocation_is_not_a_leak(*value);
    D.this_allocation_leaks_todo(cast(*u8) kept + 8);
    report := D.make_leak_report();

    defer D.deinit(*report);
    assert(report.marked_as_non_leak_allocations == 0);
    D.free(kept);
    print("ok\n");
}

//= stdout
//| ok
