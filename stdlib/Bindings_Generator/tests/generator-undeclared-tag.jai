// test: only(.LINUX,.MACOS)
// A tag that only a member or a parameter names is written as an opaque record, so the type resolves.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-undeclared-tag.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Undeclared :: struct"), "the record the member names is written");
    assert(contains(text, "Seen :: struct"), "a record the header declares is still written");
    assert(!contains(text, "Undeclared :: struct {} // Native incomplete type; pointers only.\nUndeclared"), "it is written once");
}

// Ours: generator output for undeclared tag
//= exit 0
