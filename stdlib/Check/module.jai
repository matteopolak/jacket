// A build plugin that catches mistakes common in code ported from C: fixed arrays used as pointers, and small integers added without a cast.
//
// Turn it on from the command line with `+Check`, or add [get_plugin]'s result to a workspace yourself. Pass `-no_check_bindings` to skip the binding checks.
//
// ```jai,no_run
// plugin := get_plugin();
// assert(plugin.message != null);
// ```

#module_parameters(
    // Checks each `#elsewhere` procedure against the library that provides it.
    // Sources: [@jblow-stream-2023-10-22-delivering-value-people, 0:24:34], [@alecgoncharow/tinyrenderer-jai, build.jai:254]
    CHECK_BINDINGS := true
);

// Returns the checking plugin. Every call returns the same object, with only its `message` procedure set; set `workspace` before forwarding messages to it.
//
// ```jai,no_run
// plugin := get_plugin();
// assert(plugin == get_plugin());
// ```
// Sources: [@irvingwash/mechjet, build.jai:11], [@okmatija/prizm, first.jai:137]
get_plugin :: () -> *Metaprogram_Plugin {
    #if OS == .WINDOWS plugin.message = do_error_checking;
    else plugin.message = Engine.do_error_checking;
    plugin.init = null;
    plugin.before_intercept = null;
    plugin.add_source = null;
    plugin.finish = null;
    plugin.shutdown = null;
    plugin.log_help = null;
    plugin.communication_proc = null;

    return *plugin;
}

#if OS == .WINDOWS {
    // Set to print debugging information while checking.
    // Sources: [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 1:19:22], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:25], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:39:56]
    DEBUG_BINDINGS :: false;

    #load "porting-check.jai";
    #load "check-bindings.jai";
}

#if OS != .WINDOWS {
    // The plugin's `message` callback, as [get_plugin] sets it: it checks the messages of the plugin's own workspace
    // (every message when `p` is null) as the Windows build of this module does.
    // Sources: [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:34:01], [@petengine/petengine, build/build.jai:189], [@lucasmeijer/once-campfire-jai, build.jai:135]
    do_error_checking :: Engine.do_error_checking;
}

#scope_file
#import "Compiler";

plugin: Metaprogram_Plugin;

#if OS != .WINDOWS Engine :: #import,file "engine.jai"(CHECK_BINDINGS = CHECK_BINDINGS);
