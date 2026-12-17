// test: only(.LINUX,.MACOS)
// A set of macros that an enum named for its flags collects is `enum_flags` when it has two single bits, as the two flags
// of a reallocation function are; without such a name, two values are an `enum`.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-flags-two-bits.h", #filepath));
    array_add(*options.typedef_enums_from_macros, string.["widget_flags", "WIDGET_", "generator-flags-two-bits.h"]);
    array_add(*options.typedef_enums_from_macros, string.["plain_kind", "PLAIN_", "generator-flags-two-bits.h"]);
    defer array_free(options.source_files);
    defer array_free(options.typedef_enums_from_macros);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "widget_flags :: enum_flags u32 {"), "two bits under a name for flags are flags");
    assert(contains(text, "plain_kind :: enum u32 {"), "two values under another name are an enum");
}

// Ours: generator output for flags two bits
//= exit 0
