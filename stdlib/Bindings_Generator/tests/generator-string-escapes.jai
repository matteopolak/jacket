// test: only(.LINUX,.MACOS)
// A string macro with C escapes is written with Jai's: octal becomes hex, and every escape the string holds stays valid.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-string-escapes.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "MAGIC :: \"\\x7fDOF\\x07\";"), "octal escapes are hex");
    assert(contains(text, "QUOTE ::"), "the second macro is written");
}

// Ours: generator output for string escapes
//= exit 0
