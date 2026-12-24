// test: only(.LINUX,.MACOS)
// With `infer_macro_enums`, related integer macros are written as an enum beside their constants, as `enum_flags` when
// their values are bits to combine; a lone macro, a pair of macros, a name starting with `_` and a prefix that
// negates (`NO_`, `NOT_`) form no group. With `bit_enums_are_flags`, a C enum of bits is `enum_flags` and an enum
// counting up is not.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-groups.h", #filepath));
    array_add(*options.infer_macro_enums, "generator-macro-groups.h");
    defer array_free(options.source_files);
    defer array_free(options.infer_macro_enums);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bit_enums_are_flags = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "AI :: enum_flags u32 {"), "bits are flags");
    assert(contains(text, "PASSIVE :: "), "the value drops the group's prefix");
    assert(contains(text, "\nAI_PASSIVE :: "), "the macro stays a constant");
    assert(contains(text, "MODE :: enum u32 {"), "a count is an enum");
    assert(contains(text, "NET :: enum u32 {"), "macros kept with their unsigned type still form a group");
    assert(contains(text, "CLASSB :: cast(u32) (0xffff0000);"), "a value kept with its type is a member");
    assert(contains(text, "TURN :: enum_flags u32 {"), "a shift by a sum is one bit");
    assert(!contains(text, "LONE :: enum"), "a lone macro forms no enum");
    assert(!contains(text, "TWO :: enum"), "two macros form no enum");
    assert(contains(text, "\nNO_DATA :: "), "a macro under a negating prefix stays a constant");
    assert(!contains(text, "NO :: enum"), "a negating prefix forms no group");
    assert(!contains(text, "HIDDEN :: enum"), "a name starting with an underscore forms no group");
    assert(contains(text, "Level :: enum_flags"), "a C enum of bits is flags");
    assert(contains(text, "Step :: enum "), "a C enum that counts is not flags");
}

// Ours: generator output for macro groups
//= exit 0
