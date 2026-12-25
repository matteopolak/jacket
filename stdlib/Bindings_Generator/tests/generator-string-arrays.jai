// test: only(.LINUX,.MACOS)
// An array that a string initializes keeps every character: one after a zero, and those of a wide or UTF-16 string.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-string-arrays.h", #filepath));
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
        "ZERO_INSIDE: [4] u8 : .[97, 0, 98, 0];",
        "ESCAPES: [7] u8 : .[1, 102, 34, 92, 10, 63, 0];",
        "NO_ZERO: [2] u8 : .[104, 105];",
        "SIGNED: [2] s8 : .[-1, 0];",
        "WIDE: [2] s32 : .[97, 0];",
        "FILLED: [8] s32 : .[233, 8364, 55, 0, 120, 0, 0, 0];",
        "SURROGATES: [4] u16 : .[55357, 56832, 122, 0];",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: the generator's output for arrays that strings initialize
//= exit 0
