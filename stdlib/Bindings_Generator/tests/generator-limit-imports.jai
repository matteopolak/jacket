// test: only(.LINUX,.MACOS)
// A constant that holds a limit of C's headers names the one of `Math`, so the module imports it.
#import "Basic";
#import "String";
#import "Bindings_Generator";

generate :: (header: string) -> string {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/%", #filepath, header));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;

    builder, success := generate_bindings(options);

    assert(success && !builder.failed);

    return builder_to_string(*builder);
}

main :: () {
    IMPORT :: "#import \"Math\";";
    constant := generate("generator-limit-imports.h");

    print("%\n", constant);
    assert(contains(constant, "FIRST_INDEX :: ") && contains(constant, "S32_MAX"));
    assert(contains(constant, IMPORT));

    assert(!contains(generate("generator-limit-imports-none.h"), IMPORT));
}

// Ours: generator output for limits
//= exit 0
