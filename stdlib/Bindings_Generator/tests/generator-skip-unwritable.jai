// test: only(.LINUX,.MACOS)
// A member function that cannot be written is left out with a warning; the record and the declarations after it are still written.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-skip-unwritable.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Pair :: struct"), "the record is still written");
    assert(contains(text, "reset ::"), "a member function that can be written is kept");
    assert(contains(text, "after ::"), "the declaration after it is still written");
    assert(!contains(text, "operator"), "the member function that cannot be written is left out");
}

// Ours: generator output for skip unwritable
//= exit 0
