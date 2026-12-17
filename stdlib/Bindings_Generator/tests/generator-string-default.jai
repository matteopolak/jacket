// test: only(.LINUX,.MACOS)
// A `const char *` argument with a string default keeps the default, written as the literal's bytes.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-string-default.h", #filepath));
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
    assert(contains(text, "draw ::"), "the member function is written");
    assert(contains(text, "\"%.3f\".data"), "the string default is written");
}

// Ours: generator output for string default
//= exit 0
