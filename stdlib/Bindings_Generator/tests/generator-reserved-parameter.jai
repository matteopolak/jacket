// test: only(.LINUX,.MACOS)
// A parameter or field named like the builtin type `Code` gets a leading underscore, as no declaration can be named that.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-reserved-parameter.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "_Code: u64"), "a parameter named Code is renamed");
    assert(contains(text, "_Code: s32"), "a field named Code is renamed");
    assert(!contains(text, " Code:"), "no declaration is named Code");
}

// Ours: generator output for reserved parameter
//= exit 0
