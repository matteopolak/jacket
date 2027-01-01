// `TYPECHECKED_ALL_WE_CAN` counts what still waits to be type checked, and what waited for a
// `#placeholder` is reported once the metaprogram fills it.
#import "Basic";
#import "Compiler";
#import "Sort";

PROGRAM :: #string END
#import "Basic";

#placeholder generated;

later :: () -> int { return generated; }
value :: #run later();

main :: () { print("%\n", value); }
END

#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);

    waiting: [..] s64;
    seen: [..] string;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;

        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;

            for typechecked.procedure_bodies {
                name := (cast(*Code_Procedure_Body) it.expression).header.name;
                if name == "later" || name == "main" array_add(*seen, sprint("body %", name));
            }

            for typechecked.declarations {
                name := (cast(*Code_Declaration) it.expression).name;
                if name == "value" array_add(*seen, "declaration value");
            }
        }

        if message.kind != .PHASE continue;

        phase := cast(*Message_Phase) message;
        if phase.phase != .TYPECHECKED_ALL_WE_CAN continue;

        if !waiting add_build_string("generated :: 5;", w);

        array_add(*waiting, phase.num_items_waiting_to_typecheck);
    }

    compiler_end_intercept(w);

    assert(waiting[0] == 3, "% waiting first", waiting[0]);
    assert(waiting[waiting.count - 1] == 0, "% waiting last", waiting[waiting.count - 1]);

    quick_sort(seen, compare_strings);
    assert(seen.count == 3, "%", seen);
    assert(seen[0] == "body later" && seen[1] == "body main" && seen[2] == "declaration value", "%", seen);
}

main :: () {}

// test.interpreter_only: true
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30], [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 0:08:42]
