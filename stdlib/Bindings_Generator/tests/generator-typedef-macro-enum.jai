// test: only(.LINUX,.MACOS)
// With `typedef_enums_from_macros`, an integer typedef is written as an enum of the integer type whose members are the
// macros of a header under a prefix, named without the prefix and also under the macro's name. The macros stay constants, a macro with the prefix whose
// value does not fit the type is not a member, and the records that use the typedef take the enum. A typedef of a C enum keeps its members and gets the macro that names each as an alias.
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
    assert(contains(text, "\n MONO :: cast(s32) (1);"), "a member drops the shared prefix");
    assert(contains(text, "\n CLK_MONO :: MONO;"), "and the macro's name is an alias of it");
    assert(contains(text, "\n RAW :: cast(s32) (") && contains(text, "\n CLK_RAW :: RAW;"), "a macro of macros is a member");
    assert(contains(text, "\nCLK_MONO :: 1;"), "the macro stays a constant");
    assert(!contains(text, "CLKS_MASK :: cast"), "another prefix is not a member");
    assert(!contains(text, "OTHER_VALUE :: cast"), "an unrelated macro is not a member");
    assert(!contains(text, "CLK_OFFSET_NS :: cast"), "a value that does not fit the type is not a member");
    assert(contains(text, "\nCLK_OFFSET_NS :: "), "such a macro stays a constant");
    assert(contains(text, "\n _CLM_MONO :: MONO;"), "a C enum keeps its aliases");
    assert(contains(text, "\n CLM_MONO :: MONO;"), "and gets the macro's name");
    assert(contains(text, "first: clk_t"), "a record's member takes the enum");
}

// Ours: generator output for typedef macro enum
//= exit 0
