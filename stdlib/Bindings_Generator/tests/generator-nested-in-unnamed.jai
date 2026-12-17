// test: only(.LINUX,.MACOS)
// A record declared inside a member's unnamed record is written, but its layout is not asserted by a path through the unnamed record, which does not exist.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-nested-in-unnamed.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "idseq :: struct"), "the nested record is written");
    assert(contains(text, "#assert(size_of(icmp_like) == 8);"), "the outer record is checked");
    assert(!contains(text, "icmp_like.idseq"), "the nested record has no path to assert through");
}

// Ours: generator output for nested in unnamed
//= exit 0
