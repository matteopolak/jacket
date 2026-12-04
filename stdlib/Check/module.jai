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
    CHECK_BINDINGS := true
);

// Returns the checking plugin. Every call returns the same object, with only its `message` procedure set; set `workspace` before forwarding messages to it.
//
// ```jai,no_run
// plugin := get_plugin();
// assert(plugin == get_plugin());
// ```
// Sources: [@code-375, .build/.added_strings_w1.jai:28], [@code-424, .build/.added_strings_w1.jai:20], [@code-228, .build/.added_strings_w1.jai:24]
get_plugin :: () -> *Metaprogram_Plugin {
    plugin.message = Engine.do_error_checking;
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
    DEBUG_BINDINGS :: false;
    // Selects which porting checks [check_c_porting] runs. `skip_modules` skips code that comes from imported
    // modules instead of the main program.
    C_Porting_Check_Settings :: Engine.C_Porting_Check_Settings;
    // Checks that the foreign name of an `#elsewhere` procedure header matches its Jai signature for the given
    // operating system and CPU, and returns whether it does.
    //
    // Mismatches are logged as problems. Returns true without checking when the header is not `#elsewhere`,
    // when its Jai and foreign names are the same, or when the target is not supported.
    verify_elsewhere_binding :: Engine.verify_elsewhere_binding;
    // Logs the peak and total number of bytes the binding checks used for parsing mangled types.
    print_binding_check_memory_stats :: Engine.print_binding_check_memory_stats;
    // Prints the statistics of [print_binding_check_memory_stats] when the module is built with
    // [DEBUG_BINDINGS]; otherwise does nothing.
    finish_error_checking :: Engine.finish_error_checking;
    // Reports porting mistakes in the procedure bodies of a `.TYPECHECKED` message: a fixed array used as a
    // pointer in an assignment or a call, and two small integers added without an intermediate cast.
    // `settings` turns each check on or off.
    //
    // Other message kinds are ignored. A second overload checks one typechecked procedure body.
    check_c_porting :: Engine.check_c_porting;
    // Returns whether the checks skip `node`: always for a null node, and for code from an imported module
    // when `settings.skip_modules` is set.
    should_skip :: Engine.should_skip;
    // Returns whether the type of `node` is a fixed-size array. A null node gives false.
    is_of_fixed_array_type :: Engine.is_of_fixed_array_type;
    // The plugin's `message` callback. For messages of the plugin's own workspace it runs [check_c_porting]
    // with the default settings and, when `CHECK_BINDINGS` is on, [verify_elsewhere_binding] on every
    // procedure header of a `.TYPECHECKED` message.
    // Sources: [@code-314, build/build.jai:189], [@code-176, examples/30/cpp_library/first.jai:36], [@code-210, build_examples.jai:31]
    do_error_checking :: Engine.do_error_checking;
}

#scope_file
#import "Compiler";

plugin: Metaprogram_Plugin;

#if OS == .WINDOWS Engine :: #import "internal/developer-tools/check-engine"(CHECK_BINDINGS = CHECK_BINDINGS, DEBUG_BINDINGS = DEBUG_BINDINGS);
else Engine :: #import "internal/developer-tools/check-engine"(CHECK_BINDINGS = CHECK_BINDINGS);
