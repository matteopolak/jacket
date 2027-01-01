// Ours: a procedure rewritten with `compiler_modify_procedure` keeps the declared type of its locals even when the
// metaprogram never reads a node, so a local `builder: String_Builder;` is not rewritten to `builder: ;`.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("Modification that reads no node");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, 0);
    add_build_file(tprint("%profiler-declared-type-modify-input.jai", #filepath), w);
    modified := false;

    while true {
        event := compiler_wait_for_message();
        if !event break;

        if event.kind == .TYPECHECKED for tc: (cast(*Message_Typechecked) event).procedure_bodies {
            body := tc.expression;
            if !body || !body.header || body.header.name != "collect" continue;
            // A modified body is delivered again.
            if body.body_flags & .ALREADY_MODIFIED continue;

            compiler_modify_procedure(w, body);
            modified = true;
        }

        if event.kind == .COMPLETE {
            assert((cast(*Message_Complete) event).error_code == .NONE);
            break;
        }
    }

    compiler_end_intercept(w);
    assert(modified);
}

main :: () {}
