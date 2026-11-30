#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("commands");
    options := get_build_options(w);
    options.output_executable_name = "commands";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    commands: [..] string;
    written := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers {
                    header := it.expression;
                    for header.notes if it.text == "command" array_add(*commands, copy_string(header.name));
                }

            case .PHASE;
                phase := cast(*Message_Phase) message;
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(command_list(commands), w);
                }

            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);
}

// `COMMANDS :: Command.[ .{ "greet", greet }, ... ];` for the names found.
command_list :: (names: [] string) -> string {
    builder: String_Builder;
    append(*builder, "COMMANDS :: Command.[\n");
    for names print_to_builder(*builder, "    .{ \"%\", % },\n", it, it);
    append(*builder, "];\n");
    return builder_to_string(*builder);
}

#run build();
