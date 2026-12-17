// test: only(.LINUX,.MACOS)
// A parameter written as an array with a nullability qualifier, such as `const struct timespec times[_Nullable 2]`, is a
// pointer like the same parameter without the qualifier.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-nullable-array-parameter.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.generate_library_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "use_plain ::"), "the plain array parameter is written");
    assert(contains(text, "use_pair ::"), "the nullable array parameter is written");
    assert(contains(text, "use_numbers ::"), "the nonnull array of integers is written");
}

// Ours: generator output for nullable array parameter
//= exit 0
