// test: only(.LINUX,.MACOS)
// With `c_enum_integers`, an enum value keeps its leading `_`, so a macro that names it does not declare the same constant twice.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-in-enum.h", #filepath));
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
    assert(contains(text, "\n_CLK_A :: 0;"), "the enum value keeps its underscore");
    assert(contains(text, "\nCLK_A :: 0;"), "the macro is written");

    first := find_index_from_left(text, "\nCLK_A ::");

    assert(find_index_from_right(text, "\nCLK_A ::") == first, "the macro is written once");

    port := find_index_from_left(text, "\nPORT_KIND ::");

    assert(port >= 0 && find_index_from_right(text, "\nPORT_KIND ::") == port, "a macro with an enum value's own name is written once");
    assert(contains(text, "\nPORT_OTHER :: 4;"), "the other value is written");
}

// Ours: generator output for macro in enum
//= exit 0
