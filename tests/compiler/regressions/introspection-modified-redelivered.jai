// A body that a metaprogram modifies and submits again is delivered again.
// Page: docs/spec/compile-time/messages.md, "Message order".
// Cites: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 3:23:11]
#import "Basic";
#import "Compiler";

SOURCE :: #string JAI
answer :: () -> int { return 1; }
main :: () { answer(); }
JAI

check :: () {
    w := compiler_create_workspace("modified");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);
    delivered := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;
        if message.kind != .TYPECHECKED continue;

        typechecked := cast(*Message_Typechecked) message;

        for typechecked.procedure_bodies {
            body := it.expression;

            if body.header.name != "answer" continue;

            delivered += 1;
            if delivered > 1 continue;

            for it.subexpressions {
                if it.kind != .LITERAL continue;

                (cast(*Code_Literal) it)._s64 = 2;
            }

            compiler_modify_procedure(w, body);
        }
    }

    compiler_end_intercept(w);
    assert(delivered == 2, "the body was delivered % times", delivered);
}

#run check();

main :: () {}
// test.interpreter_only: true
