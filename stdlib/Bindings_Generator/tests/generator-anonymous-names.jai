// test: only(.LINUX,.MACOS)
// Anonymous records nested in two different anonymous unions of one record, and their bit-field units, get distinct names, so the record compiles.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-anonymous-names.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "using anonymous_0_0: struct"), "the record in the first union is named after it");
    assert(contains(text, "using anonymous_1_0: struct"), "the record in the second union is named after it");
    assert(contains(text, "__bitfield_anonymous_0_0: u32"), "the bit-field unit of the first record is named after its position");
    assert(contains(text, "__bitfield_anonymous_1_1: u32"), "the bit-field unit of the second record has another name");
}

// Ours: generator output for anonymous names
//= exit 0
