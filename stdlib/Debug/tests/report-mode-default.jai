// test: only(.LINUX)
// After `init`, a failed assert asks before the program goes on. With no display to ask on, it ends.
// Ours: a failed assert after init with no display ends the program
#import "Basic";
D :: #import "Debug";

libc :: #system_library "c";
unsetenv :: (name: *u8) -> s32 #foreign libc;

main :: () {
    unsetenv("DISPLAY");
    D.init();
    assert(false, "must not be passed");
    print("went on\n");
}

//= stdout
//= exit 3
