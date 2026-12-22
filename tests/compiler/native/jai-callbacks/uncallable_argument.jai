// Ours: procedure values crossing between jaic-built programs, libraries and the interpreter
// A procedure the interpreter cannot run for native code, handed to the library.
#import "Basic";

Long_Double :: #jaic_type long_double;

plugin :: #library "libplugin";

plugin_echo :: (value: *void) -> *void #foreign plugin;

takes_long_double :: (x: Long_Double) #c_call {}

main :: () {
    print("before\n");
    plugin_echo(cast(*void) takes_long_double);
    print("after\n");
}
