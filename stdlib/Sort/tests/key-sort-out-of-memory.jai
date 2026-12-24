// Ours: sorting by key with no memory for the keys is reported
// test: should_fail("sort_by_key: out of memory")
#import "Basic";
S :: #import "Sort";

refuse :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    return null;
}

main :: () {
    values := int.[3, 1, 2];
    refusing := Allocator.{ refuse, null };

    S.sort_by_key(values, (value: int) -> int {
        return value;
    },, refusing);
}

//= stdout
