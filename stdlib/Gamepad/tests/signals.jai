// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs the native SDL library, which has no binding for Android, iOS or wasm") skip_on(.WINDOWS, reason = "reads the POSIX signal handlers")
// Reading a controller leaves Ctrl+C and a polite kill (how a launcher closes a game) working: SDL
// would otherwise catch them and wait for an event queue this module never reads.
#import "Basic";
G :: #import "Gamepad";

main :: () {
    G.init_gamepad();

    // `signal` answers with the handler it replaces; null is the default, which ends the program.
    assert(signal(SIGINT, null) == null, "SDL took SIGINT");
    assert(signal(SIGTERM, null) == null, "SDL took SIGTERM");
    print("ok\n");
}

#scope_file
SIGINT :: 2;
SIGTERM :: 15;

libc :: #system_library "libc";
signal :: (number: s32, handler: *void) -> *void #foreign libc;

// Ours: signal handlers of Jacket's Gamepad backend
//= exit 0
