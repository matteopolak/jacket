#import "Basic";
#import "POSIX";
#import "Pure_Run";
#import "Host_Call";
#import "Compiler_Call";
#import "Cycle_A";
#import "Nested_Run";

// The environment is asked first, then the other module's body is reached: the host call
// belongs to this `#run`, not to `Nested_Run`.
outer :: #run () -> int {
    getenv("HOME");
    return sixteen();
} ();

main :: () {
    print("% % % % %\n", nine, has_home, made, outer, a_and_b());
}
