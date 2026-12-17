// test: only(.LINUX,.MACOS)
// A macro defined on the clang command line configures the headers; it is not part of their API, so only
// the macros the headers define are bound.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-command-line-macros.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-DCOMMAND_LINE_SWITCH", "-DCOMMAND_LINE_VALUE=3");
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "HEADER_VALUE :: 7"), "a header's macro is bound");
    assert(contains(text, "SWITCHED_VALUE :: 9"), "the define reaches the header");
    assert(!contains(text, "COMMAND_LINE_SWITCH"), "a command-line switch is not bound");
    assert(!contains(text, "COMMAND_LINE_VALUE"), "a command-line value is not bound");
}

// Ours: generator output for command line macros
//= exit 0
