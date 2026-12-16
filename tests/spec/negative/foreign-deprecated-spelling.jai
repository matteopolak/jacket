#import "Basic";

libc :: #foreign_system_library "libc";
strlen :: (s: *u8) -> u64 #foreign libc;

main :: () {
    assert(strlen("hi".data) == 2);
}

// test.warning_contains: "`#foreign_system_library` is deprecated"
