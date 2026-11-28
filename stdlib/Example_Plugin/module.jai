// A sample metaprogram plugin that reports what the compiler tells it. Enable it with `+Example_Plugin`; each
// `-option VALUE` after it is echoed during initialization.
//
// [get_plugin] returns a [My_Plugin] with every callback set, so the module doubles as a template for a new
// plugin. The plugin prints the build phases, the counts in each typechecked message and the completion code,
// and counts every message it receives.

// The plugin record: the standard `C.Metaprogram_Plugin` followed by the plugin's own state.
My_Plugin :: struct {
    #as using base: C.Metaprogram_Plugin;
    some_state := 0; // Starts at 33 in [init] and grows by one per message; [finish] reports the difference.
}

HELP_STRING :: #string END_HELP
Example_Plugin options: repeat -option VALUE to report a value at initialization.
END_HELP

// Allocates a [My_Plugin], sets all of its callbacks and returns its embedded `Metaprogram_Plugin`.
//
// [shutdown] frees it.
get_plugin :: () -> *C.Metaprogram_Plugin {
    p := New(My_Plugin);
    p.init = init;
    p.before_intercept = before_intercept;
    p.add_source = add_source;
    p.message = message;
    p.finish = finish;
    p.shutdown = shutdown;
    p.log_help = log_help;

    return *p.base;
}

// Echoes each `-option VALUE` pair in `options` and returns true. Resets the message counter.
//
// Returns false, after printing why, for an unrecognized option or an `-option` with no value.
init :: (p: *C.Metaprogram_Plugin, options: [] string) -> bool {
    example := cast(*My_Plugin) p;
    example.some_state = INITIAL_STATE;
    index: s64;
    while index < options.count {
        if options[index] != "-option" {
            print("Example_Plugin: unrecognized option '%'.\n", options[index]);
            return false;
        }

        if index + 1 == options.count {
            print("Example_Plugin: -option requires a value.\n");
            return false;
        }

        print("Example_Plugin option: %\n", options[index + 1]);
        index += 2;
    }

    return true;
}

// Prints that interception is starting. Leaves `flags` unchanged.
before_intercept :: (p: *C.Metaprogram_Plugin, flags: *C.Intercept_Flags) {
    print("Example_Plugin: starting compiler interception.\n");
}

// Prints that the target sources are ready.
add_source :: (p: *C.Metaprogram_Plugin) {
    print("Example_Plugin: target sources are ready.\n");
}

// Counts `message`, then prints details for the kinds it knows: the phase name (and the executable name before
// it is written) for `.PHASE`, the number of declarations, headers, bodies, structs, others and total for
// `.TYPECHECKED`, and the error code for `.COMPLETE`.
//
// Other kinds are counted and otherwise ignored.
message :: (p: *C.Metaprogram_Plugin, message: *C.Message) {
    example := cast(*My_Plugin) p;
    example.some_state += 1;

    if message.kind == {
        case .PHASE;
            phase := cast(*C.Message_Phase) message;

            print("Example_Plugin phase: %\n", phase.phase);
            if phase.phase == .PRE_WRITE_EXECUTABLE print("Example_Plugin executable: %\n", phase.executable_name);
        case .TYPECHECKED;
            typed := cast(*C.Message_Typechecked) message;

            print("Example_Plugin typechecked: % declarations, % headers, % bodies, % structs, % other, % total.\n",
                typed.declarations.count, typed.procedure_headers.count, typed.procedure_bodies.count,
                typed.structs.count, typed.others.count, typed.all.count);
        case .COMPLETE;
            complete := cast(*C.Message_Complete) message;

            print("Example_Plugin complete: %\n", complete.error_code);
        case; // Other members deliberately do nothing.
    }
}

// Prints how many messages [message] counted.
finish :: (p: *C.Metaprogram_Plugin) {
    example := cast(*My_Plugin) p;
    print("Example_Plugin: observed % messages.\n", example.some_state - INITIAL_STATE);
}

// Prints a notice and frees the plugin.
shutdown :: (p: *C.Metaprogram_Plugin) {
    print("Example_Plugin: releasing plugin.\n");
    free(p);
}

// Writes [HELP_STRING] to standard output.
log_help :: (p: *C.Metaprogram_Plugin) {
    write_string(HELP_STRING);
}

#scope_file

INITIAL_STATE :: 33;

using #import "Basic";
C :: #import "Compiler";
