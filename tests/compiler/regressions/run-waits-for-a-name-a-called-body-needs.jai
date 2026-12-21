// A top-level `#run` whose callee's callee needs a name nothing declares yet waits for the
// metaprogram to add it (here at TYPECHECKED_ALL_WE_CAN), instead of failing once it has started.
#import "Basic";
#import "Compiler";

PROGRAM :: #string JAI
#import "Basic";

inner :: () -> s64 { return late_value() + 1; }
outer :: () -> s64 { return inner() * 2; }

Result :: #run outer();

main :: () { #assert Result == 86; }
JAI

#run {
    w := compiler_create_workspace("t");
    opts := get_build_options(w);
    opts.output_type = .NO_OUTPUT;
    set_build_options(opts, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);
    added := false;
    failed := false;

    while true {
        msg := compiler_wait_for_message();
        if msg.kind == .PHASE && !added {
            phase := cast(*Message_Phase) msg;
            if phase.phase == .TYPECHECKED_ALL_WE_CAN {
                add_build_string("late_value :: () -> s64 { return 42; }", w);
                added = true;
            }
        }

        if msg.kind == .COMPLETE {
            failed = (cast(*Message_Complete) msg).error_code != .NONE;
            break;
        }
    }

    compiler_end_intercept(w);
    assert(added && !failed);
}

main :: () {
    print("ok\n");
}

// Ours: when a top-level run starts, relative to the names its callees need.

// test.interpreter_only: true
