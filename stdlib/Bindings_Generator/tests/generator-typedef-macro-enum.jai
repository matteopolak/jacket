// test: only(.LINUX,.MACOS)
// With `typedef_enums_from_macros`, an integer typedef is written as an enum of the integer type whose members are the
// macros of a header under a prefix, named as in the header. The macros stay constants, a macro with the prefix whose
// value does not fit the type is not a member, and the records that use the typedef take the enum. A typedef of a C enum keeps the C names of its members, without leading `_`.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-typedef-macro-enum.h", #filepath));
    array_add(*options.typedef_enums_from_macros, string.["clk_t", "CLK_", "generator-typedef-macro-enum.h"]);
    array_add(*options.typedef_enums_from_macros, string.["clm_t", "CLM_", "generator-typedef-macro-enum.h"]);
    defer array_free(options.source_files);
    defer array_free(options.typedef_enums_from_macros);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "clk_t :: enum s32 {"), "the typedef is an enum of its integer type");
    assert(!contains(text, "clk_t :: s32;"), "the typedef is not also written as an integer");
    assert(contains(text, "CLK_MONO :: cast(s32) (1);"), "a member keeps the macro's name");
    assert(contains(text, "CLK_RAW :: cast(s32) (CLK_MONO + 3);"), "a macro of macros is a member");
    assert(contains(text, "\nCLK_MONO :: 1;"), "the macro stays a constant");
    assert(!contains(text, "CLKS_MASK :: cast"), "another prefix is not a member");
    assert(!contains(text, "OTHER_VALUE :: cast"), "an unrelated macro is not a member");
    assert(!contains(text, "CLK_OFFSET_NS :: cast"), "a value that does not fit the type is not a member");
    assert(contains(text, "\nCLK_OFFSET_NS :: "), "such a macro stays a constant");
    assert(contains(text, "CLM_MONO :: cast(u32) (6);"), "the members of a C enum keep their prefix");
    assert(!contains(text, "\n    MONO :: "), "and are not shortened");
    assert(contains(text, "first: clk_t"), "a record's member takes the enum");
}
