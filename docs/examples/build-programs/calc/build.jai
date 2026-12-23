#import "Basic";
#import "Compiler";
#import "String";

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    trace := array_find(arguments, "trace");

    w := compiler_create_workspace("calc");
    options := get_build_options(w);
    options.output_executable_name = "calc";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), w);

    builtins: [..] string;
    calc_import: *Message;
    written := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .IMPORT;
                imported := cast(*Message_Import) message;
                if imported.module_name == "Calc" calc_import = message;

            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers {
                    header := it.expression;
                    for header.notes {
                        if it.text != "builtin" continue;
                        _, has_prefix := calc_name(header.name);
                        if !has_prefix {
                            compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
                        }
                        array_add(*builtins, copy_string(header.name));
                    }
                }

            case .PHASE;
                phase := cast(*Message_Phase) message;
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(function_table(builtins), w, calc_import);
                }

                if phase.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", phase.executable_name);

            case .COMPLETE;
                break;

            case;
        }
    }

    compiler_end_intercept(w);
}

// `FUNCTIONS :: Function.[ .{ "max", builtin_max }, ... ];` for the procedures found.
function_table :: (procedures: [] string) -> string {
    builder: String_Builder;

    append(*builder, "FUNCTIONS :: Function.[\n");
    for procedures print_to_builder(*builder, "    .{ \"%\", % },\n", calc_name(it), it);
    append(*builder, "];\n");

    return builder_to_string(*builder);
}

PREFIX :: "builtin_";

// The calculator's name for a builtin: its procedure's name without PREFIX, and whether it had it.
calc_name :: (procedure: string) -> name: string, has_prefix: bool {
    if procedure.count <= PREFIX.count || string.{ PREFIX.count, procedure.data } != PREFIX return procedure, false;
    return string.{ procedure.count - PREFIX.count, procedure.data + PREFIX.count }, true;
}

#run build();
