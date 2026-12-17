// test: only(.LINUX,.MACOS)
// With `typedef_enums_from_macros`, macros under a prefix that no typedef of the rule's name collects are written as an
// enum of that name: an `enum_flags` of 32 bits when the values are bits to combine, with the shortened names and the
// macro's name as an alias. The macros stay constants, and a value that does not fit 32 bits is no member.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-standalone-macro-enum.h", #filepath));
    array_add(*options.typedef_enums_from_macros, string.["sm_flags", "SM_INIT_", "generator-standalone-macro-enum.h"]);
    defer array_free(options.source_files);
    defer array_free(options.typedef_enums_from_macros);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "sm_flags :: enum_flags u32 {"), "the group is a flags enum of 32 bits");
    assert(contains(text, "\n A :: cast(u32) (0x1);") && contains(text, "\n SM_INIT_A :: A;"), "a member drops the prefix and the macro's name is an alias");
    assert(contains(text, "\n ALL :: cast(u32) ("), "a macro of macros is a member");
    assert(contains(text, "\nSM_INIT_A :: 0x1;"), "the macro stays a constant");
    assert(!contains(text, "HUGE :: cast"), "a value that does not fit 32 bits is no member");
    assert(contains(text, "\nSM_INIT_HUGE :: "), "such a macro stays a constant");
    assert(!contains(text, "OTHER :: cast"), "an unrelated macro is not a member");
}

// Ours: generator output for standalone macro enum
//= exit 0
