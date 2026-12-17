// A `#foreign` procedure's header carries ELSEWHERE at TYPECHECKED.
#import "Basic";
#import "Compiler";

#run {
    workspace := compiler_create_workspace("Original foreign metadata probe");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string("libc :: #system_library \"libc\";\noriginal_abs :: (x: s32) -> s32 #foreign libc \"abs\";\nmain :: () {}\n", workspace);
    checked := false;

    while true {
        message := compiler_wait_for_message();
        if !message break;

        if message.workspace == workspace && message.kind == .TYPECHECKED {
            for item: (cast(*Message_Typechecked) message).procedure_headers {
                header := item.expression;
                if header.name != "original_abs" continue;

                assert((header.procedure_flags & .ELSEWHERE) != 0);
                assert(header.foreign_function_name == "abs");
                checked = true;
            }
        }

        if message.workspace == workspace && message.kind == .COMPLETE break;
    }

    compiler_end_intercept(workspace);
    assert(checked);
}

main :: () {}
// Cites: [@jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree, 0:07:22], [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 1:35:58]
