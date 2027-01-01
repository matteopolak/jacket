// The tree of a `while name := cond` loop prints as it was written, and a body replaced by that
// tree compiles.
// Ours: the condition of such a loop is the declaration of the name.
#import "Basic";
#import "Compiler";
#import "Program_Print";
#import "String";

PROGRAM :: #string END
#import "Basic";

main :: () { n := 3; while left := n { n -= 1; print("% ", left); } }
END

#run {
    workspace := compiler_create_workspace("while binding");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string(PROGRAM, workspace);
    replaced := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE, "the program failed");
            break;
        }

        if message.kind != .TYPECHECKED continue;

        for (cast(*Message_Typechecked) message).procedure_bodies {
            if it.expression.header.name != "main" || replaced continue;

            builder: String_Builder;

            print_expression(*builder, it.expression);
            printed := builder_to_string(*builder);
            wanted := "while left := n {";

            assert(find_index_from_left(printed, wanted) >= 0, "%", printed);
            compiler_modify_procedure(workspace, it.expression);
            replaced = true;
        }
    }

    compiler_end_intercept(workspace);
    assert(replaced);
}

main :: () {}

// test.interpreter_only: true
