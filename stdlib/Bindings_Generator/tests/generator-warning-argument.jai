// test: only(.LINUX,.MACOS)
// A warning from a header read through `-include` does not stop the generator.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-warning-argument.h", #filepath));
    array_add(*options.extra_clang_arguments, "-include", tprint("%driven/generator-warning-prelude.h", #filepath));
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "WARNED_COUNT :: 3"), "the listed header's macro is bound");
}

// Ours: generator output for warning argument
//= exit 0
