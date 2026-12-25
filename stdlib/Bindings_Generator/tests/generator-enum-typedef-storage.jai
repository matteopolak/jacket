// test: only(.LINUX,.MACOS)
// A negative value of an enum whose underlying type is a typedef stays negative as a constant.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-enum-typedef-storage.hpp", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.generate_library_declarations = false;
    options.strip_flags = 0;
    options.enum_values_as_constants = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    for expected: string.[
        "LEVEL_LOW :: -1;",
        "LEVEL_HIGH :: 2;",
        "BYTE_LOW :: -128;",
        "WORD_HIGH :: 4294967295;",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: the generator's output for enums whose underlying type is a typedef
//= exit 0
