// test: only(.LINUX,.MACOS)
// A function that the compiler also knows as a builtin, such as `strlen`, is written with its `size_t` result.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-builtin-size.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.path_fragments_to_treat_as_non_system_paths, "string.h");
    defer array_free(options.path_fragments_to_treat_as_non_system_paths);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "strlen ::"), "strlen is written");
    assert(contains(text, "strcspn ::"), "strcspn is written");
}

// Ours: generator output for builtin size
//= exit 0
