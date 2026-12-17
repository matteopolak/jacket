// test: only(.LINUX,.MACOS)
// With `c_enum_integers`, enum members are untyped integers and the enum is its integer type, so flags or'd together pass to either parameter as in C.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-c-enum-integers.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.c_enum_emulation = true;
    options.c_enum_integers = true;
    options.strip_enum_prefixes = false;
    options.auto_detect_enum_prefixes = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Flags :: u32;"), "the enum is its integer type");
    assert(contains(text, "FLAG_A :: 1;"), "a member is an untyped integer");
    assert(contains(text, "FLAG_BOTH :: "), "a member built from others is written");
    assert(!contains(text, "enum"), "no Jai enum is written");
}

// Ours: generator output for c enum integers
//= exit 0
