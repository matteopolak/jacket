// Builds `app/main.jai`, writing what it needs from the notes in it, and then a second program that
// runs the commands of the first. `command_app.rs` compares all of the output with `expected.txt`.
// Cites: [@jblow-stream-2021-07-21-discussion-about-notes, 1:40:00]
#import "Basic";
#import "Compiler";
#import "Sort";
#import "String";

Command :: struct {
    name: string;
    help: string;
    takes_name: bool;
}

Record :: struct {
    name: string;
    members: [..] string;
    // The number of parameters of a polymorphic struct.
    parameters: int;
}

commands: [..] Command;
records: [..] Record;
refused: int;
scratch: string;

workspace_for :: (name: string, executable: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);

    if executable.count {
        options.output_path = scratch;
        options.intermediate_path = tprint("%/%-objects", scratch, name);
        options.output_executable_name = executable;
    } else {
        options.output_type = .NO_OUTPUT;
    }

    set_build_options(options, w);

    return w;
}

has_note :: (notes: [] *Code_Note, text: string) -> bool {
    for notes if it.text == text return true;

    return false;
}

// Registers a procedure with an `@command` note, refusing a signature the table cannot call.
register_command :: (header: *Code_Procedure_Header) {
    if !has_note(header.notes, "command") return;

    takes_name := false;

    if header.arguments.count {
        takes_name = header.arguments.count == 1 && header.arguments[0].type == type_info(string);

        if !takes_name {
            refused += 1;
            compiler_report(tprint("the command `%` takes something other than one string", header.name), make_location(header), .ERROR_CONTINUABLE);
            return;
        }
    }

    command: Command;
    command.name = copy_string(header.name);
    command.takes_name = takes_name;

    for header.notes {
        if begins_with(it.text, "help: ") command.help = copy_string(slice(it.text, 6, it.text.count - 6));
    }

    array_add(*commands, command);
}

register_record :: (code: *Code_Struct) {
    if !has_note(code.notes, "serialize") return;

    record: Record;
    record.name = copy_string(code.defined_type.name);

    for code.block.members {
        if it.kind != .DECLARATION continue;

        member := cast(*Code_Declaration) it;

        if member.flags & .IS_CONSTANT continue;

        array_add(*record.members, copy_string(member.name));
    }

    if code.arguments_block record.parameters = code.arguments_block.members.count;

    for records if it.name == record.name return;

    array_add(*records, record);
}

serializers :: () -> string {
    builder: String_Builder;

    append(*builder, "serialize :: (builder: *String_Builder, value: $T) {\n    print_to_builder(builder, \"%\", value);\n}\n");
    append(*builder, "serialize :: (builder: *String_Builder, value: [] $T) {\n    append(builder, \"[\");\n    for value {\n        if it_index append(builder, \" \");\n        serialize(builder, it);\n    }\n    append(builder, \"]\");\n}\n");

    for records {
        type := it.name;

        if it.parameters {
            type = tprint("%($T)", it.name);
            assert(it.parameters == 1, "% has % parameters", it.name, it.parameters);
        }

        print_to_builder(*builder, "serialize :: (builder: *String_Builder, value: %) {\n    append(builder, \"%{\");\n", type, it.name);

        for member: it.members {
            print_to_builder(*builder, "    append(builder, \"%1%2=\");\n    serialize(builder, value.%2);\n", ifx it_index then " " else "", member);
        }

        append(*builder, "    append(builder, \"}\");\n}\n");
    }

    return builder_to_string(*builder);
}

command_table :: () -> string {
    builder: String_Builder;

    append(*builder, "run_command :: (name: string, rest: [] string) -> bool {\n    if name == {\n");

    for commands {
        print_to_builder(*builder, "        case \"%1\"; %1(%2);\n", it.name, ifx it.takes_name then "rest[0]" else "");
    }

    append(*builder, "        case; return false;\n    }\n    return true;\n}\n");

    return builder_to_string(*builder);
}

help_command :: () -> string {
    return "help :: () {\n    for COMMAND_HELP print(\"%\\n\", it);\n} @command @\"help: lists the commands\"\n";
}

help_lines :: () -> string {
    builder: String_Builder;

    append(*builder, "COMMAND_HELP :: string.[");

    for commands print_to_builder(*builder, "\"%: %\", ", it.name, it.help);

    append(*builder, "];\n");

    return builder_to_string(*builder);
}

by_name :: (a: Command, b: Command) -> int {
    return compare(a.name, b.name);
}

// Compiles `app/main.jai`. The serializers and `help` are added when the first round of type
// checking is done, and the table once the notes of `help`, itself added code, have been seen.
build_app :: () -> bool {
    w := workspace_for("app", "app");

    compiler_begin_intercept(w);
    add_build_file(tprint("%app/main.jai", #filepath), w);
    rounds := 0;
    succeeded := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            succeeded = (cast(*Message_Complete) message).error_code == .NONE;
            break;
        }

        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;

            for typechecked.procedure_headers register_command(it.expression);
            for typechecked.structs register_record(it.expression);
        }

        if message.kind != .PHASE continue;
        if (cast(*Message_Phase) message).phase != .TYPECHECKED_ALL_WE_CAN continue;

        rounds += 1;

        if rounds == 1 {
            add_build_string(serializers(), w);
            add_build_string(help_command(), w);
        } else if rounds == 2 {
            bubble_sort(commands, by_name);
            add_build_string(help_lines(), w);
            add_build_string(command_table(), w);
        }
    }

    compiler_end_intercept(w);

    return succeeded;
}

// Compiles a second program from what the first one declared: it runs each command of the first.
// This is the runner of docs/spec/compile-time/metaprogram.md, "Test runner": one executable that starts
// a separately compiled one.
build_runner :: () {
    builder: String_Builder;

    append(*builder, "#import \"Basic\";\n#import \"Process\";\nCOMMANDS :: string.[");

    for commands print_to_builder(*builder, "\"%\", ", it.name);

    print_to_builder(*builder, "];\nTAKES_NAME :: bool.[");

    for commands print_to_builder(*builder, "%, ", it.takes_name);

    print_to_builder(*builder, "];\nAPP :: \"%/app\";\n", scratch);

    append(*builder, #string END
run :: (arguments: .. string) {
    command: [..] string;
    array_add(*command, ifx OS == .WINDOWS then tprint("%.exe", APP) else APP);
    for arguments array_add(*command, it);

    result, output := run_command(..command, capture_and_return_output = true);

    assert(result.exit_code == 0, "% failed: %", command, result.exit_code);
    for split(output, "\n") if it.count print("    %\n", trim_right(it, "\r"));
}

main :: () {
    print("> app\n");
    run();

    for COMMANDS {
        print("> app %\n", it);
        if TAKES_NAME[it_index] run(it, "world");
        else run(it);
    }

    print("> app internal\n");
    run("internal");
}
#import "String";
END);

    w := workspace_for("runner", "runner");

    add_build_string(builder_to_string(*builder), w);
}

build :: () {
    set_build_options_dc(.{ do_output = false });
    arguments := get_build_options().compile_time_command_line;

    assert(arguments.count >= 1, "pass the folder for what is written: `- <folder> [bad]`");
    // The path goes into a string literal of the second program.
    scratch = replace(arguments[0], "\\", "/");

    if arguments.count > 1 {
        // The refused program: nothing is written for it.
        w := workspace_for("refused", "");

        compiler_begin_intercept(w);
        add_build_file(tprint("%app/bad.jai", #filepath), w);

        while true {
            message := compiler_wait_for_message();

            if message.kind == .COMPLETE break;
            if message.kind != .TYPECHECKED continue;

            for (cast(*Message_Typechecked) message).procedure_headers register_command(it.expression);
        }

        compiler_end_intercept(w);
        print("refused % command\n", refused);

        return;
    }

    assert(build_app(), "the application builds");
    bubble_sort(records, (a, b) => compare(a.name, b.name));

    for commands print("command %%: %\n", it.name, ifx it.takes_name then " (name)" else "", it.help);

    for records print("serializer for %, members %\n", it.name, it.members.count);

    build_runner();
}

#run build();

main :: () {}
