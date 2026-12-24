// test: only(.LINUX,.MACOS)
// A visitor leaves out a function-like macro or a macro that names a type as it does any declaration.
#import "Basic";
#import "String";
#import "Bindings_Generator";

omit_private :: (declaration: *Declaration, parent: *Declaration) -> Declaration_Visit_Result {
    if !parent && begins_with(declaration.name, "PRIVATE_") {
        declaration.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    return .RECURSE;
}

generate :: (omit: bool) -> string {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-omitted-macros.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bind_function_like_macros = true;
    options.bind_type_macros = true;
    if omit options.visitor = omit_private;

    builder, success := generate_bindings(options);

    assert(success && !builder.failed);

    return builder_to_string(*builder);
}

main :: () {
    everything := generate(false);

    for string.["KEPT", "PRIVATE_TWICE", "USES_PRIVATE", "PRIVATE_WORD", "WORD"] assert(contains(everything, tprint("\n% :: ", it)), "% is bound", it);

    some := generate(true);

    print("%\n", some);
    for string.["KEPT", "WORD"] assert(contains(some, tprint("\n% :: ", it)), "% is bound", it);

    assert(!contains(some, "PRIVATE"), "a macro that uses one that is left out is left out too");
}

// Ours: generator output with a visitor that leaves out macros
//= exit 0
