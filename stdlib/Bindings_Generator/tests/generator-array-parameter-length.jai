// test: only(.LINUX,.MACOS)
// A parameter written as an array with a length keeps it as a pointer to that array; an array with no length is a pointer to its element.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-array-parameter-length.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.generate_library_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "a: *[2] s32"), "a sized array parameter points to the array");
    assert(contains(text, "b: *[4] *u8") || contains(text, "b: *[4] *s8"), "an array of pointers keeps its length");
    assert(contains(text, "c: *s32"), "an unsized array parameter points to its element");
    assert(contains(text, "d: *[2] [3] s32"), "a two-dimensional array parameter points to the whole array");
    assert(contains(text, "e: *[3] s32"), "an array of unknown length points to its first row");
}

// Ours: generator output for array parameter length
//= exit 0
