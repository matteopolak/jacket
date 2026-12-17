// A body's TYPECHECKED subexpressions are its own nodes: the notes of a procedure or macro it
// calls from another module (`assert`'s `@AssertsArgument`) are not among them, so the first
// body to call it has as many as the next.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";
first :: (x: int) -> int { assert(x > 0); return x; }
second :: (x: int) -> int { assert(x > 0); return x; }
main :: () { print("%\n", first(1) + second(2)); }
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    first_count, second_count := -1;

    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;

                for typechecked.procedure_bodies {
                    name := it.expression.header.name;
                    if name != "first" && name != "second" continue;

                    for sub: it.subexpressions assert(sub.kind != .NOTE, "% holds the note at line %", name, sub.location.l0);
                    if name == "first" first_count = it.subexpressions.count;
                    else second_count = it.subexpressions.count;
                }
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    assert(first_count > 0 && first_count == second_count, "first % and second % differ", first_count, second_count);
    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34], [@jblow-stream-2021-07-21-discussion-about-notes, 2:58:18]
