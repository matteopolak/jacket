// test: only(.LINUX,.MACOS)
// Ours: records with a template instance as a base, or with two bases that hold data.
// A record whose layout the generator cannot describe is written as its bytes, with its size and alignment, and says so:
// what holds it or points at it is still written.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-opaque-record.hpp", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Float_Track :: struct"), "a record with a template instance as its base");
    assert(contains(text, "Both :: struct"), "a record with two bases that hold data");
    assert(contains(text, "bytes: [16] u8 #align 8;"), "its size and alignment are kept");
    assert(contains(text, "C++ layout has no Jai form"), "the output says why it is bytes");
    assert(contains(text, "offset_of(Holder, \"next\")"), "what holds one is written");
}

//= exit 0
