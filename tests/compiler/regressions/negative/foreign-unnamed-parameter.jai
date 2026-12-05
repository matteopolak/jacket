// A procedure declaration names its parameters; only a procedure type may leave them out.
#import "Basic";

abs_value :: (s32) -> s32 #foreign libc "abs";
libc :: #system_library "libc";

main :: () {
    print("%\n", abs_value(-3));
}
