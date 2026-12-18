#import "Basic";
#import "Compiler";

// A metaprogram that reads a TYPECHECKED message only in a procedure it calls, not in its own loop,
// still finds the message's lists filled: the compiler knows what that helper reads before it
// builds the first message.

PROGRAM :: #string DONE
Spinner :: struct @Script { speed: float; }
update :: (spinner: *Spinner, dt: float) {}
main :: () {}
DONE

Seen :: struct {
    structs: [..] string;
    procedures: [..] string;
}

note :: (seen: *Seen, message: *Message_Typechecked) {
    for message.structs {
        node := it.expression;
        if !node.defined_type continue;

        for note: node.notes if note.text == "Script" array_add(*seen.structs, node.defined_type.name);
    }

    for message.procedure_headers {
        if it.expression.name == "update" array_add(*seen.procedures, it.expression.name);
    }
}

inspect :: () -> string {
    workspace := compiler_create_workspace("helper");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);

    compiler_begin_intercept(workspace);
    add_build_string(PROGRAM, workspace);

    seen: Seen;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind == .TYPECHECKED note(*seen, cast(*Message_Typechecked) message);
    }

    compiler_end_intercept(workspace);

    return sprint("structs % procedures %", seen.structs, seen.procedures);
}

SEEN :: #run inspect();

main :: () {
    print("%\n", SEEN);
}

// Ours: jaic's tracking of what a metaprogram's helpers read from a message
//= stdout
//| structs ["Spinner"] procedures ["update"]
//= stderr
