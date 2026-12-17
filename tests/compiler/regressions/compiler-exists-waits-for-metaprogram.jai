// `#if #exists(name)` in the program waits for a name the metaprogram is about to add, as the
// Profiler module does with `__profiler`: it decides false only once nothing more can arrive.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";

#if #exists(added_by_metaprogram) {
    seen :: true;
} else {
    seen :: false;
}

#if #exists(never_added) {
    never_seen :: true;
} else {
    never_seen :: false;
}

#run assert(seen && !never_seen);
main :: () {}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    added := false;

    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .PHASE;
                if !added {
                    add_build_string("added_by_metaprogram: int;", w);
                    added = true;
                }
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    compiler_end_intercept(w);
    assert(added);
    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:364], [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59]
