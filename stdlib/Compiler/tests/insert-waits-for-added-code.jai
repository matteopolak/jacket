// An `#insert` of a name that a metaprogram adds after `TYPECHECKED_ALL_WE_CAN` waits for it.
#import "Basic";
C :: #import "Compiler";

#run {
    w := C.compiler_create_workspace("insert waits");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    C.set_build_options(options, w);
    C.compiler_begin_intercept(w);
    C.add_build_string("#insert generated_code; main :: () { total = total + 1; }", w);
    added := false;
    finished := false;

    while true {
        message := C.compiler_wait_for_message();

        assert(message != null);

        if message.kind == .PHASE {
            phase := cast(*C.Message_Phase) message;

            if phase.phase == .TYPECHECKED_ALL_WE_CAN && !added {
                C.add_build_string("generated_code :: #string END\ntotal := 41;\nEND;\n", w);
                added = true;
            }
        } else if message.kind == .COMPLETE {
            finished = (cast(*C.Message_Complete) message).error_code == .NONE;
            break;
        }
    }

    C.compiler_end_intercept(w);
    assert(added && finished);
}

main :: () {
    print("ok\n");
}

// Cites: [@gabrielmfern/forbear, build.jai:468], [@corruptmemory/jai-wayland, first.jai:295]
//= stdout
//| ok
//= stderr
