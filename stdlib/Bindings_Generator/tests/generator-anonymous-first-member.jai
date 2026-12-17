// test: only(.LINUX,.MACOS)
// A record that starts with an anonymous union keeps the layout of the C record: the member after the union sits where C puts it, with no `#align` that would move it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-anonymous-first-member.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "offset_of(Info, \"page_size\") == 4"), "the member after the union is checked at its C offset");
    assert(!contains(text, "page_size: u32 #align"), "the member after the union takes no alignment of the record");
}

// Ours: generator output for anonymous first member
//= exit 0
