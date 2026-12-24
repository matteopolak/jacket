// test: only(.LINUX,.MACOS)
// A default member initializer or default argument that calls a function has no Jai form: the member or parameter is
// written without a value and says so, and the record and the function are still written.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-initializer-call.hpp", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Soa_Float3 :: struct"), "the record is written");
    assert(contains(text, "lanes: s32 = cast(s32) (4);"), "a value that has a Jai form stays");
    assert(contains(text, "x: Float4 #align 4;"), "a member whose initializer is a call has no value");
    assert(contains(text, "C++ initializes it with a call"), "the output says that C++ initializes the member");
    assert(contains(text, "Ticket :: struct"), "a call inside an operator is found too");
}

// Ours: generator output for a default that calls a function
//= exit 0
