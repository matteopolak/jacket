// test: only(.LINUX,.MACOS)
// The macros of a header are bound when one of the headers it includes includes it back.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-back-include.h", #filepath));

    defer array_free(options.source_files);

    options.add_generator_command = false;
    options.bind_function_like_macros = true;
    builder, ok := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(ok);
    text := builder_to_string(*builder);

    defer free(text);
    assert(contains(text, "BACK_LAST :: 3;"), text);
    assert(contains(text, "BACK_PART :: 1;"), text);
    assert(contains(text, "BACK_SUM :: inline (a: u32) -> u32"), text);
}

// Ours: generator output for a header that its own include includes back
//= exit 0
