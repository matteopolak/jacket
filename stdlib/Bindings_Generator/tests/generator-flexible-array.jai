// test: only(.LINUX,.MACOS)
// A flexible array member is a zero-length array, so the record keeps the size the header gives it; a pointer there would add eight bytes.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-flexible-array.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "content: [0] u8;"), "the packed record's flexible member");
    assert(contains(text, "name: [0] u8;"), "the other record's flexible member");
    assert(contains(text, "#assert(size_of(recipe) == 4);"), "the packed record keeps its size");
}

// Ours: generator output for flexible array
//= exit 0
