// test: only(.LINUX,.MACOS)
// A record whose members are all anonymous unions has no storage of its own: the unions are its whole layout.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-anonymous-only.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "first: u32"), "the first union's members are bound");
    assert(contains(text, "width: u32"), "the second union's members are bound");
    assert(!contains(text, "__storage"), "no byte array stands in for the unions");
}

// Ours: generator output for anonymous only
//= exit 0
