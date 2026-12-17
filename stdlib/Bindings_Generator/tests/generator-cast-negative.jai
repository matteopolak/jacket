// test: only(.LINUX,.MACOS)
// A macro that casts a negative constant to an unsigned type, even inside parentheses, keeps the low bits as C does.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-cast-negative.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "ASSOC_ALL :: cast(u32) (0xffffffff);"), "a parenthesized negative constant keeps the low bits of its type");
    assert(contains(text, "PLAIN :: cast(u32)"), "another constant is an ordinary cast");
}

// Ours: generator output for cast negative
//= exit 0
