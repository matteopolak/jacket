// test: only(.LINUX,.MACOS)
// The operators of a macro work on C's integer types. Where Jai's untyped constants would give another value, the macro is the
// value C gives it; the header checks each of them.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-widths.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.generate_library_declarations = false;
    options.strip_flags = 0;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    for expected: string.[
        "HALF_WORD :: (cast,trunc(u64) -1) >> 1;",
        "HALF_SUFFIX :: 2147483647;",
        "CAST_DIVIDED :: (cast,trunc(u32) -1) / 2;",
        "PROMOTED :: 65536;",
        "SHIFTED_BYTE :: 256;",
        "NAMED :: 2147483647;",
        "COMPARED :: 1;",
        "WRAPPED :: 0;",
        "SHIFTED_OUT :: 3;",
        "REMAINDER :: 5;",
        "KEPT_BYTE :: (cast(u8) 3) | 4;",
        "KEPT_WIDE :: (cast(u64) 1) << 40;",
        "KEPT_NAMES :: LAST - FIRST + 1;",
        "LARGEST_BYTE :: cast(u8) (0xff);",
        "LARGEST_S64 :: cast(s64) (LARGEST_U64 >> 1);",
        "SMALLEST_S64 :: cast,trunc(s64) ~LARGEST_S64;",
        "KEPT_NAME :: WRAPPED;",
        "KEPT_FLAG :: 1 << 31;",
        "KEPT_FLAGS :: 1 << 31 | 1;",
        "SIGN_SHIFTED :: -1;",
        "KEPT_UNSIGNED :: ONE << 4;",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: the generator's output for macros whose value depends on C's integer types
//= exit 0
