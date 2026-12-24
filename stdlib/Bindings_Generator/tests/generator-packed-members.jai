// test: only(.LINUX,.MACOS)
// In a packed record every member more aligned than the record says so, otherwise the record takes the greatest of their alignments.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-packed-members.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "a: u32 #align 1;"), "the first member");
    assert(contains(text, "b: u32 #align 1;"), "the second member");
    assert(contains(text, "#assert(align_of(packed) == 1);"), "the record is not aligned");
    assert(contains(text, "value: s32 #align 1;") && contains(text, "rest: s16 #align 1;"), "members off their alignment in a record aligned further");
}

// Ours: generator output for packed members
//= exit 0
