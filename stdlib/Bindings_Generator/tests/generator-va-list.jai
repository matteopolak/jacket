// test: only(.LINUX,.MACOS)
// With `bind_referenced_system_types`, a `va_list` a declaration names is left to the module that uses it: the builtin type behind it has no declaration to write.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-va-list.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.bind_referenced_system_types = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "format ::"), "the function that takes a va_list pointer is written");
    assert(!contains(text, "__builtin_va_list"), "the builtin list type is not written");
    assert(!contains(text, "__gnuc_va_list ::"), "the typedef of the builtin list type is not written");
}

// Ours: generator output for va list
//= exit 0
