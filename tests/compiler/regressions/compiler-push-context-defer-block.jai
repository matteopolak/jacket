// `push_context,defer_pop` keeps the context pushed for the rest of its scope: the block of its
// Code_Push_Context holds those statements, so code that visits the blocks of a body never meets
// a null one.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";
f :: () {
    ctx: Context;
    push_context,defer_pop ctx;
    print("one\n");
    print("two\n");
}
main :: () { f(); }
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    inside := 0;

    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .TYPECHECKED;
                for group: (cast(*Message_Typechecked) message).procedure_bodies {
                    body := cast(*Code_Procedure_Body) group.expression;
                    if body.header.name != "f" continue;

                    // The statements after the push are its block's, not also the parent's.
                    assert(body.block.statements.count == 2);

                    for statement: body.block.statements {
                        if statement.kind != .PUSH_CONTEXT continue;

                        push := cast(*Code_Push_Context) statement;
                        assert(push.block != null);
                        inside = push.block.statements.count;
                    }
                }
            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);
    assert(inside == 2);
    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@acoto87/jai-modules, meta/module.jai:143], [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:49:00]
