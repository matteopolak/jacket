// test: only(.LINUX,.MACOS)
// A parameter whose type is a union marked `transparent_union` takes the type of the union's first member, which is how
// C passes it; any other union parameter stays the union.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-transparent-union-parameter.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.generate_library_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "address: *address,"), "a transparent union parameter takes its first member's type");
    assert(contains(text, "value: ordinary"), "an ordinary union parameter stays the union");
}

// Ours: generator output for a transparent union parameter
//= exit 0
