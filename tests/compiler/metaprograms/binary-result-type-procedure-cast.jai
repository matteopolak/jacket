#import "Compiler";

// A procedure named through a scope and cast (`cast(*void) Namespace.work`) has the procedure's type
// in the typechecked body, as every other binary operator has its result type.
#run {
    workspace := compiler_create_workspace("Typed procedure cast");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string("Namespace :: struct { work :: () {} } main :: () { address := cast(*void) Namespace.work; }", workspace);

    while true {
        message := compiler_wait_for_message();
        if !message break;

        if message.kind == .TYPECHECKED {
            for tc: (cast(*Message_Typechecked) message).procedure_bodies {
                for node: tc.subexpressions if node.kind == .BINARY_OPERATOR && !node.type
                    compiler_report("Typed binary result descriptor is missing from a TYPECHECKED procedure body");
            }
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(workspace);
}

main :: () {}
// Ours: a procedure cast through a scope keeps its type in the typechecked body.
