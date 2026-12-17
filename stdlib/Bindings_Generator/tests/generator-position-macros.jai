// test: only(.LINUX,.MACOS)
// A macro that reads the place it is used at (`__LINE__`, `__FILE__`, `__func__`, or a macro that does) has
// no value of its own: the generator does not bind it as the line of its definition.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-position-macros.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "LIMIT :: 3"), "a macro with a value is bound");
    assert(!contains(text, "HERE ::"), "__LINE__ is not bound");
    assert(!contains(text, "WHERE ::"), "__FILE__ is not bound");
    assert(!contains(text, "FUNCTION_NAME ::"), "__func__ is not bound");
    assert(!contains(text, "AT ::"), "a macro that is another position macro is not bound");
    assert(!contains(text, "HERE_AND_NOW ::"), "a macro that combines a position macro is not bound");
}

// Ours: generator output for position macros
//= exit 0
