// A metaprogram that modifies a body on a condition the change makes false, without looking at
// `body_flags`, changes it once: the body delivered again does not meet the condition.
// Page: docs/spec/compile-time/messages.md, "Message order".
// Cites: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 3:23:11]
#import "Basic";
#import "Compiler";

SOURCE :: #string JAI
answer :: () -> int { return 1; }
main :: () { answer(); }
JAI

check :: () {
    w := compiler_create_workspace("modified once");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);
    delivered := 0;
    changed := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE);
            break;
        }

        if message.kind != .TYPECHECKED continue;

        typechecked := cast(*Message_Typechecked) message;

        for typechecked.procedure_bodies {
            body := it.expression;

            if body.header.name != "answer" continue;

            delivered += 1;
            assert(delivered < 5, "the body keeps being delivered");
            ones := false;

            for it.subexpressions {
                if it.kind != .LITERAL continue;

                literal := cast(*Code_Literal) it;

                assert(literal._s64 == ifx delivered == 1 then 1 else 2, "delivery % holds %", delivered, literal._s64);
                if literal._s64 != 1 continue;

                literal._s64 = 2;
                ones = true;
            }

            if ones {
                compiler_modify_procedure(w, body);
                changed += 1;
            }
        }
    }

    compiler_end_intercept(w);
    assert(changed == 1, "changed % times", changed);
    assert(delivered == 2, "delivered % times", delivered);
}

#run check();

main :: () {}
// test.interpreter_only: true
