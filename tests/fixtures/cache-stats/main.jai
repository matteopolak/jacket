#import "Basic";
#import "Pure_Run";
#import "Host_Call";
#import "Compiler_Call";
#import "Cycle_A";
#import "Nested_Run";

libc :: #system_library "libc";
getenv :: (name: *u8) -> *u8 #foreign libc;

// The environment is asked first, then the other module's body is reached: the host call
// belongs to this `#run`, not to `Nested_Run`.
outer :: #run () -> int {
    getenv("HOME");
    return sixteen();
} ();

main :: () {
    print("% % % % %\n", nine, has_home, made, outer, a_and_b());
}
