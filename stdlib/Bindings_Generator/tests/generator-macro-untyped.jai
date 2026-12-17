// test: only(.LINUX,.MACOS)
// A macro the generator can only bind by its value is an untyped integer when it fits, so it converts to any integer type as in C.
// With `bind_function_like_macro_uses`, a macro written through a function-like macro is bound this way too.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-untyped.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bind_function_like_macro_uses = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "CENTER :: 805240832;"), "the value of a function-like macro's use is an untyped integer");
    assert(contains(text, "PAIR_SIZE :: 8;"), "the value of a sizeof is an untyped integer");
}

// Ours: generator output for macro untyped
//= exit 0
