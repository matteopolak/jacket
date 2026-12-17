// test: only(.LINUX,.MACOS)
// With `INLINED_FUNCTIONS` stripped, an inline function and an inline specialization of a function template are left out
// of the output, since the library has no symbol for them; a function the library exports is kept.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-inline-specialization.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST | .INLINED_FUNCTIONS;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "exported ::"), "a function the library exports is written");
    assert(!contains(text, "helper"), "an inline function is left out");
    assert(!contains(text, "identifier_of"), "an inline specialization of a template is left out");
}

// Ours: generator output for inline specialization
//= exit 0
