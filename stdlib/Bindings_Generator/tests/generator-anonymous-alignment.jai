// test: only(.LINUX,.MACOS)
// A record whose first member is an anonymous union has its alignment from a later member: the union carries it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-anonymous-alignment.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "} #align 16;"), "the record's alignment is written on the union");
}

// Ours: generator output for anonymous alignment
//= exit 0
