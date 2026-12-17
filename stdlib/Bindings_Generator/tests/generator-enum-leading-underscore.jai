// test: only(.LINUX,.MACOS)
// An enum's values lose their leading underscores unless two values would then share a name, as the
// `__IS_upper` and `_IS_upper` of C library headers do: those keep them.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-enum-leading-underscore.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "__IS_upper :: cast(u32) (1)"), "the value keeps its underscores when another has the same name without them");
    assert(contains(text, "_IS_upper :: cast(u32) (4)"), "the other keeps its single underscore");
}

// Ours: generator output for enum leading underscore
//= exit 0
