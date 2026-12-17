// test: only(.LINUX,.MACOS)
// A macro the generator can only bind by its value is an untyped integer when it fits, so it converts to any integer type as in C.
// Without `bind_function_like_macro_uses`, a macro written through a function-like macro is left out, so a program can
// declare the constant itself; the other macros are bound as before.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-untyped.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(!contains(text, "CENTER :: "), "a use of a function-like macro is not bound by default");
    assert(contains(text, "CENTER_MASK :: "), "a plain macro is bound");
    assert(contains(text, "PAIR_SIZE :: 8;"), "the value of a sizeof is an untyped integer");
}

// Ours: generator output for macro function like
//= exit 0
