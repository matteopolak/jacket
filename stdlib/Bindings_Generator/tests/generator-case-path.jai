// test: only(.LINUX,.MACOS)
// A path fragment that makes a system header bound matches the header's path however it is capitalized.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-case-path.h", #filepath));
    array_add(*options.extra_clang_arguments, tprint("-isystem%driven/Mixed_Case", #filepath));
    array_add(*options.path_fragments_to_treat_as_non_system_paths, "Mixed_Case");
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    defer array_free(options.path_fragments_to_treat_as_non_system_paths);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "CASE_SYSTEM_LIMIT :: 9"), "the macro of the header under the named folder is bound");
}

// Ours: generator output for case path
//= exit 0
