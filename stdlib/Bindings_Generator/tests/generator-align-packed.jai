// test: only(.LINUX,.MACOS)
// With `align_packed_records` a packed record has the alignment of its members only when that changes nothing else in it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-align-packed.h", #filepath));
    defer array_free(options.source_files);
    options.align_packed_records = true;
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "#assert(align_of(natural) == 8);"), "every member stays, so the record is aligned");
    assert(contains(text, "#assert(align_of(moved) == 1);"), "a member would move");
    assert(contains(text, "#assert(align_of(shorter) == 1);"), "the size would grow");
}

// Ours: generator output for packed records that restate unpacked ones
//= exit 0
