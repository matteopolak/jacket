// A top-level `#run`, `#assert` or `#poke_name` that names something a metaprogram adds later
// waits for it, like the bodies and conditions that need a name nothing declares yet. The name
// arrives with the first typechecked message, after the directives were first reached.
#import "Basic";
#import "Compiler";

LATE :: #string JAI
LATE_VALUE :: 7;

late_poked :: (x: int) -> int {
    return x * LATE_VALUE;
}

late_run :: () {
    print("late run\n");
}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%top-level-directives-wait-target/main.jai", #filepath), w);

    added := false;

    while true {
        message := compiler_wait_for_message();

        if message.workspace != w continue;

        if message.kind == {
            case .TYPECHECKED;
                if !added {
                    add_build_string(LATE, w);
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
// Cites: [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59], [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30]
