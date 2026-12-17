// test: only(.LINUX,.MACOS)
// A pointer that defaults to the integer zero (what `NULL` is where a header defines it that way) is written with `null`, for
// functions, members and members that need a wrapper for a reference argument.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-pointer-zero-default.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Bar ::"), "the function is written");
    assert(contains(text, "overlay: *u8 = null"), "a zero default of a pointer is null");
    assert(contains(text, "end: *u8 = null"), "a member takes it too");
    assert(contains(text, "label: *u8 = null"), "so does a member with a wrapper");
}

// Ours: generator output for pointer zero default
//= exit 0
