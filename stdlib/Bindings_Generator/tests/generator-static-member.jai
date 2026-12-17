// test: only(.LINUX,.MACOS)
// A static data member of a C++ record is not a field: it adds nothing to the record's layout, so the record has only its instance fields.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-static-member.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "value: s32"), "the instance field is written");
    assert(!contains(text, "total"), "the static member is not a field");
    assert(!contains(text, "scratch"), "the static array is not a field");
}

// Ours: generator output for static member
//= exit 0
