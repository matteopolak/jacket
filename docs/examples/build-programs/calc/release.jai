#import "Basic";
#import "Compiler";
#import "String";
#import "Extensions/Build_Profile";

// What the hooks share while the program builds.
State :: struct {
    w: Workspace;
    builtins: [..] string;
    calc_import: *Message;
    written: bool;
}

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    trace := array_find(arguments, "trace");

    state: State;
    state.w = compiler_create_workspace("calc");
    options := get_build_options(state.w);
    // The settings of `--release` or `--profile NAME`. Fields set after this win.
    apply_build_profile(*options);
    options.output_executable_name = "calc";
    options.output_path = "bin";
    set_build_options(options, state.w);

    compiler_begin_intercept(state.w);
    add_build_file("main.jai", state.w);
    add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), state.w);

    // The table goes into Calc, and there is no hook for imports, so take that message first.
    while !state.calc_import {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind != .IMPORT continue;

        imported := cast(*Message_Import) message;
        if imported.module_name == "Calc" state.calc_import = message;
    }

    wait_for_build(state.w, .{ data = *state, typechecked = collect_builtins, phase = on_phase });
}

collect_builtins :: (message: *Message_Typechecked, data: *void) {
    state := cast(*State) data;

    for message.procedure_headers {
        header := it.expression;
        for header.notes {
            if it.text != "builtin" continue;
            _, has_prefix := calc_name(header.name);
            if !has_prefix {
                compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
            }
            array_add(*state.builtins, copy_string(header.name));
        }
    }
}

on_phase :: (message: *Message_Phase, data: *void) {
    state := cast(*State) data;

    if message.phase == .TYPECHECKED_ALL_WE_CAN && !state.written {
        state.written = true;
        add_build_string(function_table(state.builtins), state.w, state.calc_import);
    }

    if message.phase == .POST_WRITE_EXECUTABLE print("release.jai: wrote %\n", message.executable_name);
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
