// test: only(.LINUX,.MACOS)
// A typedef named `__..._t` is replaced by its target wherever it is used, including the compiler's own 128-bit typedefs, which have no declaration to write.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-underscore-typedef.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "a: U128"), "the builtin 128-bit typedef is its type");
    assert(contains(text, "[2] S128"), "an array of it too");
    assert(contains(text, "w: u32"), "a typedef of the header is its type");
    assert(!contains(text, "__"), "no `__` name is written");
}

// Ours: generator output for underscore typedef
//= exit 0
