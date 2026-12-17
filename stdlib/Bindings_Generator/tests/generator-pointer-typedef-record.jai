// test: only(.LINUX,.MACOS)
// A record that only a pointer typedef names is written under a name made from the typedef.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-pointer-typedef-record.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "_anonymous_handle :: struct"), "the record takes a name from the typedef");
    assert(contains(text, "anonymous_handle :: *_anonymous_handle"), "the typedef names a pointer to it");
}

// Ours: generator output for pointer typedef record
//= exit 0
