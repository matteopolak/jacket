// test: only(.LINUX,.MACOS)
// The SDK of the target is only looked for when the options name one of its libraries.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-packed-members.h", #filepath));
    defer array_free(options.source_files);
    options.os = .MACOS;
    options.cpu = .ARM64;
    options.add_generator_command = false;
    builder, success := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(success && contains(text, "packed :: struct"), "a header that needs no SDK is read on every host");
}

// Ours: generator output for a target whose SDK is not installed
//= exit 0
