// test: only(.LINUX,.MACOS)
// A default argument that constructs a record from one value per field is written as the record's aggregate, so the function is not dropped.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-constructor-default.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    array_add(*options.flatten_namespaces, "Lib");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Place :: (size: Vec2 = Vec2.{0.0, 1.0})"), "the constructor call is the aggregate of its arguments");
}

// Ours: generator output for constructor default
//= exit 0
