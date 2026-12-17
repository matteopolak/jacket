// Without the memory debugger the leak markers do nothing, but their argument is still evaluated.
#import "Basic";

discarded: int;

side_effect :: () -> *void {
    discarded += 1;
    return *discarded;
}

main :: () {
    this_allocation_is_not_a_leak(side_effect());
    this_allocation_leaks_todo(side_effect());
    this_allocation_does_not_propagate_leak_ownership(side_effect());
    assert(discarded == 3);
    print("ok\n");
}

// Cites: [@arnaudvalensi/squirrel-whisperer, src/main.jai:54], [@jblow-2023-05-15-treemap-viewer-part-4, 1:41:54]
//= stdout
//| ok
//= exit 0
