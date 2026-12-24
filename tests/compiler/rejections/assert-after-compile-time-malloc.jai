// Ours: a `#run` that allocates loads none of the program's libraries, so a missing one does not
// stand in for the assert that follows.
libc :: #system_library "libc";
malloc :: (size: u64) -> *void #foreign libc;
missing :: #library,link_always "no_such_library_of_this_test";

ALLOCATED :: #run -> bool {
    return malloc(16) != null;
};

#assert !ALLOCATED "the program's own assert";

main :: () {}
