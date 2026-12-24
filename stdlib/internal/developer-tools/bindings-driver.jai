// Generates the Jai bindings for `options` and returns them in a `String_Builder`, and whether that worked.
//
// Normalizes the options first. Options without `source_files` give output without declarations and succeed.
// On failure `success` is false, with errors logged, and the builder holds no output. With `log_results`, the
// size of the output is logged. The caller frees the builder with `free_buffers`.
// Sources: [@gabrielmfern/forbear, build.jai:351], [@orangelightning219/jai-modules, assimp/generate.jai:72], [@lainlayer/xchatger, first.jai:30]
generate_bindings :: (_options: Generate_Bindings_Options, log_results := false) -> generated_result: String_Builder, success: bool {
    return binding_output(_options, log_results, .JAI);
}

#scope_module

// Returns the arguments of `type`, or of the type of `func` when `type` is null, for every printing mode.
//
// Returns an empty slice when there is no function type. Asserts that `mode` is a known mode.
_default_get_func_args_for_printing :: (func: *Function, type: *Function_Type, mode: Arg_Print_Mode) -> [] *Declaration {
    assert(mode == .OUTER_WRAPPER || mode == .FOREIGN_FUNC_DECLARATION || mode == .INNER_WRAPPER_CALL, "unknown argument print mode");
    if !type && func && func.type type = func.type.type_of_function;
    if !type return .{};
    return type.arguments;
}

#load "binding-options-normalization.jai";

// Returns a copy of `original_options` with the defaults that depend on the target filled in, and whether
// that worked.
//
// - Empty `system_include_paths`, and [GENERATOR_DEFAULT_SYSTEM_INCLUDE_PATH] where it is listed, are asked of the
//   C compiler, as it would search them for `extra_clang_arguments`: with `-nostdlibinc` the headers of the machine
//   running the generator are not in the list.
// - `-target` is added to `extra_clang_arguments` unless it has one.
// - Apple and Android targets without `system_library_search_paths` get them from their SDK or NDK.
// - The static library suffix defaults to `.a` off Windows, and the shared one to `.so` for Android.
// - Empty `library_search_paths` become the working directory.
// - Path fragments for non-system paths are lowercased.
// - `libnames`, `system_library_names`, `libpaths` and `system_library_paths` are moved to their
//   replacements, with a warning.
//
// Returns false, with an error logged, when there is no default target or no SDK root. The arrays in the
// result are copies that the caller frees. [generate_bindings] does this itself.
normalize_options :: (original_options: Generate_Bindings_Options) -> Generate_Bindings_Options, bool {
    state: Binding_Options_Normalization;
    state.options = original_options;
    accepted := binding_normalize_options(*state);

    // Returned arrays/text belong to the caller allocator. Only the private
    // ownership descriptor is released here; high-level generation keeps it.
    array_free(state.owned_text);

    return state.options, accepted;
}

// Writes to `filename` the C source of the wrappers for the functions the headers define `static`.
//
// Each wrapper is named `<static_wrapper_prefix><name>` and calls its function, which the bindings call it by
// (`static_wrapper_prefix`). The source starts with `options.header`, which includes the headers. Variadic functions are
// skipped. Returns false, with an error logged, when the options have no prefix, generation fails or the file cannot be
// written.
generate_static_wrappers :: (_options: Generate_Bindings_Options, filename: string) -> success: bool {
    if !_options.static_wrapper_prefix {
        log_error("Bindings_Generator: static wrappers need static_wrapper_prefix\n");
        return false;
    }

    result, ok := binding_output(_options, false, .STATIC_WRAPPERS);

    defer free_buffers(*result);
    if !ok return false;

    if !write_entire_file(filename, *result, false) {
        log_error("Bindings_Generator: could not write static wrappers %\n", filename);
        return false;
    }

    return true;
}

// Writes to `filename` a C++ source that has a library define the functions its headers define inline.
//
// A compiler writes an inline function only into code that uses it, so the bindings name symbols that a library built from
// its own sources does not have. The source uses each of them in one procedure, `options.inline_definitions_name`, that
// nothing calls. Compile it with the library; it starts with `options.header`, which includes the headers. No file is
// written when the headers define none. Returns false, with an error logged, when the options have no name, generation
// fails or the file cannot be written.
generate_inline_definitions :: (_options: Generate_Bindings_Options, filename: string) -> success: bool {
    if !_options.inline_definitions_name {
        log_error("Bindings_Generator: inline definitions need inline_definitions_name\n");
        return false;
    }

    result, ok := binding_output(_options, false, .INLINE_DEFINITIONS);

    defer free_buffers(*result);
    if !ok return false;
    if !builder_string_length(*result) return true;

    if !write_entire_file(filename, *result, false) {
        log_error("Bindings_Generator: could not write inline definitions %\n", filename);
        return false;
    }

    return true;
}

// Writes to `filename` the C++ source of wrappers that give the C++ functions of `options` C-callable names.
//
// Wraps the functions that have a library and a mangled native name. Private, protected and deprecated
// functions, operators and Objective-C methods are skipped. Returns false, with an error logged, when
// generation fails or the file cannot be written.
generate_bridge :: (_options: Generate_Bindings_Options, filename: string) -> success: bool {
    result, ok := binding_output(_options, false, .CPP_BRIDGE);

    defer free_buffers(*result);
    if !ok return false;

    if !write_entire_file(filename, *result, false) {
        log_error("Bindings_Generator: could not write C++ bridge %\n", filename);
        return false;
    }

    return true;
}

#scope_file
#load "binding-canonical-driver.jai";
#load "generator-whole-alignment.jai";

binding_output :: (_options: Generate_Bindings_Options, log_results: bool, kind: Binding_Output_Kind) -> generated_result: String_Builder, success: bool {
    return binding_canonical_output(_options, log_results, kind);
}

#scope_export
// Generates the Jai bindings for `options` and writes them to the file `filename`.
//
// Returns false, with an error logged, when generation fails or the file cannot be written. With
// `log_results`, the size of the output is logged.
// Sources: [@gabrielmfern/forbear, build.jai:351], [@orangelightning219/jai-modules, assimp/generate.jai:72], [@lainlayer/xchatger, first.jai:30]
generate_bindings :: (options: Generate_Bindings_Options, filename: string, log_results := true) -> success: bool {
    result, ok := generate_bindings(options, log_results = log_results);

    defer free_buffers(*result);
    if !ok return false;

    if !write_entire_file(filename, *result, false) {
        log_error("Bindings_Generator: could not write %\n", filename);
        return false;
    }

    return true;
}

// Returns the directories that the C compiler searches for system headers when it targets `os` and `cpu`.
//
// Asks the compiler, so it must be installed. Framework directories are left out. Returns an empty slice,
// with an error logged, when there is no default target or the compiler is missing or fails. The strings and
// the array are copies that the caller frees.
// Sources: [@gabrielmfern/forbear, build.jai:343], [@bsalmon842/bs_modules, ktx/generate.jai:55], [@apilatosba/nvidia_sadeg, modules/Vulkan_Memory_Allocator/generate.jai:102]
get_default_system_include_paths :: (os := OS, cpu := CPU) -> [] string {
    triple := binding_target_triple(os, cpu);

    if !triple {
        log_error("Bindings_Generator: no default target for OS % CPU %; pass a triple to binding_probe_include_paths\n", os, cpu);
        return .{};
    }

    return binding_probe_include_paths(triple);
}

#scope_module

// Returns whether `identifier` is made of ASCII letters, digits and `_`, and does not start with a digit.
//
// The empty string is not an identifier. Keywords are not checked.
looks_like_valid_identifier :: (identifier: string) -> bool {
    if !identifier return false;

    for c, index: identifier {
        if (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || c == #char "_" continue;
        if index > 0 && c >= #char "0" && c <= #char "9" continue;
        return false;
    }

    return true;
}

// The directories the C compiler searches for `triple`'s system headers. `arguments` are the clang arguments of the
// parse: `-nostdinc` and `-nostdlibinc` take the compiler's own directories out of the list, as they do out of the parse,
// and the language they name (`-x c++`) puts its library's directories first.
binding_probe_include_paths :: (triple: string, arguments: [] string = .{}) -> [] string {
    result: [..] string;

    compiler_path, compiler_is_clang := gp_compiler_path();

    if !compiler_path {
        log_error("Bindings_Generator: no C compiler found to ask for the system include directories.\nLooked for: %clang-bindings/compiler-path.txt, clang and cc on PATH%\nInstall clang (macOS: xcode-select --install) or put one on PATH.\n", #filepath, ifx OS == .MACOS then ", xcrun --find clang" else "");
        return .{};
    }

    language := "c";

    for argument: arguments {
        if argument == "-x" && it_index + 1 < arguments.count language = arguments[it_index + 1];
        else if argument.count > 2 && S.begins_with(argument, "-x") language = S.slice(argument, 2, argument.count - 2);
    }

    command: [..] string;

    defer array_free(command);
    array_add(*command, compiler_path, "-E", "-x", language, "-", "-v", ifx compiler_is_clang then tprint("--target=%", triple) else "-w");
    if compiler_is_clang for argument: arguments if argument == "-nostdinc" || argument == "-nostdlibinc" array_add(*command, argument);

    status, output, errors, timed_out := P.run_command(..command, capture_and_return_output = true);

    defer free(output);
    defer free(errors);

    if status.type != .EXITED || status.exit_code != 0 || timed_out {
        log_error("Bindings_Generator: asking % for its system include directories failed\n%", compiler_path, errors);
        return .{};
    }

    lines := S.split(errors, "\n");

    defer free(lines.data);
    active := false;

    for line: lines {
        line := line;
        if line == "#include <...> search starts here:" {
            active = true;
            continue;
        }

        if line == "End of search list." break;
        if !active continue;
        while line.count > 0 && line[0] == #char " " line = S.slice(line, 1, line.count - 1);

        suffix := " (framework directory)";
        if line.count >= suffix.count && S.slice(line, line.count - suffix.count, suffix.count) == suffix continue;
        if line.count > 0 array_add(*result, copy_string(line));
    }

    if !active log_error("Bindings_Generator: C compiler did not provide an include search list\n");

    return .{ result.count, result.data };
}

#scope_module
#import "Basic";
#import "File";
Target_Triple :: #import "internal/target-triple";
P :: #import "Process";
S :: #import "String";

binding_target_triple :: (os: Operating_System_Tag, cpu: CPU_Tag) -> string {
    return Target_Triple.default_target_triple(os, cpu);
}
