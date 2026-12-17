// test: only(.LINUX,.MACOS)
// A function that shares its name with a struct is kept: the struct keeps the name, and the function gets a trailing underscore and links to the C name.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-struct-function-name.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "statvfs :: struct"), "the struct is declared");
    assert(contains(text, "statvfs_ :: (path: *u8, buf: *statvfs) -> s32 #c_call #foreign"), "the function is declared beside it");
    assert(contains(text, "\"statvfs\""), "the function links to the C name");
    assert(contains(text, "flock :: struct"), "the flock struct is declared");
    assert(contains(text, "flock_ :: (fd: s32, operation: s32)"), "the flock function is declared beside it");
}

// Ours: generator output for struct function name
//= exit 0
