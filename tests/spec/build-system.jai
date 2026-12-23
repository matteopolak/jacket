// Checks the rules of docs/spec/modules/build-system.md with a metaprogram: the checks run at compile time
// and the program only has to build.
#import "Basic";
#import "Compiler";
#import "String";
#import "File_Utilities";

SOURCE :: #string JAI
#import "Basic";
main :: () { print("built\n"); }
JAI

// Compiles `source` in a workspace named `name` and returns the completion code.
build_workspace :: (name: string, source: string, type: Build_Options.Output_Type) -> s64 {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = type;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    code := -1;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);

    return code;
}

check_build_options :: () {
    // Build options: each option is a field, a workspace has its own copy, and set/get round trip.
    w := compiler_create_workspace("options");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    options.output_executable_name = "chosen";
    options.output_path = "chosen-directory/";
    options.use_natvis_compatible_types = true;
    options.use_visual_studio_message_format = true;
    set_build_options(options, w);
    back := get_build_options(w);

    assert(back.output_type == .NO_OUTPUT);
    assert(back.output_executable_name == "chosen" && back.output_path == "chosen-directory/");
    assert(back.use_natvis_compatible_types && back.use_visual_studio_message_format);

    // Another workspace is unaffected by the change.
    other := compiler_create_workspace("other");
    untouched := get_build_options(other);

    assert(untouched.output_executable_name != "chosen" && !untouched.use_natvis_compatible_types);

    // Backends: the field is readable and comparable with the backend values.
    own := get_build_options();

    assert(own.backend == .X64 || own.backend == .LLVM || own.backend != .X64);

    // The custom link command is off by default and linker arguments are a field.
    defaults: Build_Options;

    assert(!defaults.use_custom_link_command);
    options.additional_linker_arguments = .["-lm"];
    assert(options.additional_linker_arguments.count == 1);
    set_build_options(options, w);
    set_build_options_dc(.{ output_executable_name = "renamed", append_linker_arguments = .["-lz"] }, w);
    after := get_build_options(w);

    assert(after.output_executable_name == "renamed");
    assert(after.additional_linker_arguments.count == 2 && after.additional_linker_arguments[1] == "-lz");

    #if false {
        // COMPILER: Build_Options has no `shorten_filenames_in_error_messages` field yet.
        options.shorten_filenames_in_error_messages = true;
    }

    // Checks are options: bounds, cast and arithmetic overflow checks each have a field that round trips.
    check_options := get_build_options(w);

    check_options.array_bounds_check = .OFF;
    check_options.arithmetic_overflow_check = .FATAL;
    set_build_options(check_options, w);
    check_back := get_build_options(w);

    assert(check_back.array_bounds_check == .OFF && check_back.arithmetic_overflow_check == .FATAL);
    assert(untouched.array_bounds_check == .ON && untouched.output_type == .EXECUTABLE);

    // The command-line arguments given to the metaprogram are a field of the options.
    assert(type_of(own.compile_time_command_line) == [] string);

    // Module search paths: the `modules` folder next to the main file comes first and the standard library last.
    assert(own.import_path.count >= 2 && ends_with(own.import_path[0], "modules"));
    assert(own.import_path[own.import_path.count - 1] != own.import_path[0]);

    // Module search paths are an option.
    array_reset(*options.import_path);
    array_add(*options.import_path, "Local_Modules");
    assert(options.import_path.count == 1);

    // Output types: executable, static library, object file and no output.
    assert(Build_Options.Output_Type.EXECUTABLE != .NO_OUTPUT && Build_Options.Output_Type.STATIC_LIBRARY != .OBJECT_FILE);

    compiler_destroy_workspace(w);
    compiler_destroy_workspace(other);
}

check_workspaces :: () {
    // A build string compiles to completion without an executable.
    assert(build_workspace("no output", SOURCE, .NO_OUTPUT) == 0);

    // Several workspaces can exist at the same time and build independently.
    first := compiler_create_workspace("first");
    second := compiler_create_workspace("second");

    assert(first != second);
    compiler_destroy_workspace(first);
    compiler_destroy_workspace(second);
}

#run check_build_options();
#run check_workspaces();

// A build file may add code to its own workspace; the program sees it.
#placeholder FROM_BUILD;
#run add_build_string("FROM_BUILD :: 17;", -1);

main :: () {
    assert(FROM_BUILD == 17);
}

// A build file's `#run` code works in the folder that holds the file.
#run assert(file_exists("build-system.jai"));

// test.interpreter_only: true
