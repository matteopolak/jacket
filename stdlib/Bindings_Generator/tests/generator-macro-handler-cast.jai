// test: only(.LINUX,.MACOS)
// A macro that casts a small integer to a procedure type, such as the C library's `SIG_IGN`, is a constant of that type.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-handler-cast.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "HANDLER_DEFAULT :: cast(handler_t)"), "the default handler is written as a handler");
    assert(contains(text, "HANDLER_IGNORE :: cast(handler_t)"), "the ignoring handler is written as a handler");
    assert(contains(text, "HANDLER_ERROR :: cast,trunc(handler_t)"), "the error handler is written with all its bits");
}

// Ours: generator output for macro handler cast
//= exit 0
