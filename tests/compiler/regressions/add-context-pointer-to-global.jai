// An `#add_context` field whose default is the address of a file-scope variable. Computing the
// context's defaults runs that expression, which must not ask for the context being built.
#import "Basic";

Settings :: struct {
    level := 3;
}

default_settings: Settings;
other_settings := Settings.{ level = 9 };

#add_context settings: *Settings = *default_settings;

level_now :: () -> int {
    return context.settings.level;
}

AT_COMPILE_TIME :: #run level_now();

main :: () {
    #assert AT_COMPILE_TIME == 3;
    assert(context.settings == *default_settings);
    assert(level_now() == 3);

    default_settings.level = 4;
    assert(level_now() == 4);

    push_context,defer_pop;
    context.settings = *other_settings;
    assert(level_now() == 9);
}
// Cites: [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:25], [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 0:59:26]
