// test: only(.LINUX,.MACOS)
// With `typed_enum_constants`, the constants of a named enum have the enum's type, so `flags := WIN_A | WIN_B` is the enum and
// passes where a parameter takes it. The constants of an enum that is not named stay untyped integers.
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
    array_add(*options.typed_enum_constants, "ec_win_flags");
    defer array_free(options.typed_enum_constants);
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "\nEC_WIN_FULL :: ec_win_flags.FULL;"), "a constant of the named enum has its type");
    assert(contains(text, "\nEC_WIN_DESKTOP :: ec_win_flags.DESKTOP;"), "so does one that combines bits");
    assert(contains(text, "operator & :: inline (a: u32, b: ec_win_flags) -> u32"), "an integer of the enum's type combines with them, as in C");
    assert(!contains(text, "(a: u32, b: ec_flags)") && !contains(text, "(a: u32, b: ec_mode)"), "no other enum gets the operators");
    assert(contains(text, "\nEC_FLAG_A :: 1;"), "a constant of another enum is still untyped");
    assert(contains(text, "\nEC_MODE_SLOW :: 2;"), "so is one of an enum that is not flags");
}

// Ours: generator output for typed enum constants
//= exit 0
