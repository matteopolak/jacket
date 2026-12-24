// Ours: procedure values crossing between jaic-built programs, libraries and the interpreter
// The same procedure where the library finds it in memory and calls it.
#import "Basic";

Long_Double :: #jaic_type long_double;

plugin :: #library "libplugin";

plugin_call :: (slot: *void) #foreign plugin;

takes_long_double :: (x: Long_Double) #c_call {}

main :: () {
    slot := takes_long_double;
    print("before\n");
    plugin_call(*slot);
    print("after\n");
}
