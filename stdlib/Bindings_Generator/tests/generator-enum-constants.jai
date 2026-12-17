// test: only(.LINUX,.MACOS)
// With `enum_values_as_constants`, a C enum is an enum whose members drop the shared prefix and also read under their
// C names, and each member is also an untyped integer constant under its C name, so constants or'd together pass where
// the enum is the type, as they do in C. A macro of the same name already declares the constant.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-enum-constants.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bit_enums_are_flags = true;
    options.enum_values_as_constants = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "ec_flags :: enum_flags u32 {"), "the enum is a type");
    assert(contains(text, "\n A :: cast(u32) (1);") && contains(text, "\n EC_FLAG_A :: A;"), "a member drops the prefix and reads under its C name");
    assert(contains(text, "\nEC_FLAG_A :: 1;"), "a member is also an untyped constant");
    assert(contains(text, "\nEC_FLAG_BOTH :: 3;"), "so is a member built from others");
    assert(contains(text, "\nEC_MODE_SLOW :: 2;"), "so is a member of another enum");
    assert(contains(text, "ec_win_flags :: enum_flags u32 {"), "an enum named for flags may have a combination with a bit of its own");
    assert(contains(text, "ec_mode :: enum u32 {"), "values that are not bits make a plain enum");
    assert(contains(text, "flags: ec_flags"), "a record's member takes the enum");

    constants := 0;
    index := 0;

    while true {
        found := find_index_from_left(text, "\nEC_FLAG_C :: ", index);
        if found < 0 break;

        constants += 1;
        index = found + 1;
    }

    assert(constants == 1, "a macro of the same name declares the constant once");
}

// Ours: generator output for enum constants
//= exit 0
