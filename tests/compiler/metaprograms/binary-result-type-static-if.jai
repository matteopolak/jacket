#import "Compiler";

// The operands of `||` in an `#if` condition have their result types in the typechecked body, as every other binary
// operator has, whichever branch the target takes.
#run {
    workspace := compiler_create_workspace("Typed static condition operands");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string("work :: (mode: s64) -> s64 { #if OS == .MACOS || OS == .LINUX { if mode == 1 return 2; } return mode; } main :: () { work(1); }", workspace);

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
// Ours: the Check plugin of jaic
