// test: only(.LINUX,.MACOS)
// Ours: a member of a type that depends on a template parameter.
// A member whose type has no Jai form is written as its bytes, with its alignment, and says so: the record and what
// uses it are still written.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-opaque-member.hpp", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Animation :: struct"), "the record is written");
    assert(contains(text, "control: [16] u8"), "the member keeps its size");
    assert(contains(text, "offset_of(Animation, \"control\") == 8"), "and its place");
    assert(contains(text, "Its C++ type has no Jai form"), "the output says why the member is bytes");
    assert(contains(text, "animation: Animation"), "what holds the record is written");
    assert(contains(text, "size_of(Player) == 16"), "a reference is as large as a pointer");
    assert(contains(text, "control: [8] u8"), "and its bytes are a pointer's");
}

//= exit 0
