// test: only(.LINUX,.MACOS)
// A listed header that a later header includes again still has its macros evaluated.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-reincluded-source.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "REINCLUDED_LIMIT :: 40"), "the macro of the listed header is bound");
}

// Ours: generator output for reincluded source
//= exit 0
