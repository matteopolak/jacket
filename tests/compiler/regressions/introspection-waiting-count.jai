// `num_items_waiting_to_typecheck` is not 0 while code waits for a name the metaprogram has yet to add.
// Page: docs/spec/compile-time/messages.md, "Type checking completion".
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 0:59:22]
#import "Basic";
#import "Compiler";

SOURCE :: #string JAI
#placeholder LATE;

use :: () -> int { return LATE; }
main :: () { use(); }
JAI

check :: () {
    w := compiler_create_workspace("waiting");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);
    counts: [..] s64;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;
        if message.kind != .PHASE continue;

        phase := cast(*Message_Phase) message;

        if phase.phase != .TYPECHECKED_ALL_WE_CAN continue;

        array_add(*counts, phase.num_items_waiting_to_typecheck);
        if counts.count == 1 add_build_string("LATE :: 4;", w);
    }

    compiler_end_intercept(w);
    assert(counts.count >= 2 && counts[0] > 0 && counts[counts.count - 1] == 0, "waiting items: %", counts);
}

#run check();

main :: () {}

// test.interpreter_only: true
