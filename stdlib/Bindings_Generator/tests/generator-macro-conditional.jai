// test: only(.LINUX,.MACOS)
// A macro that chooses between two values with the conditional operator, such as the limit of a message queue's segments, is
// written as an `ifx` expression.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-conditional.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "CAPPED :: ifx LIMIT <= 0xffff then LIMIT else 0xffff;"), "the capped limit is a conditional");
    assert(contains(text, "PICKED :: ifx (LIMIT > 10) then (LIMIT / 2) else 0x0;"), "a parenthesized condition stays");
}

// Ours: generator output for macro conditional
//= exit 0
