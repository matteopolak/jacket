// test: only(.LINUX,.MACOS)
// An enum's values lose the enum's own name as a prefix; a value named by some other prefix loses the prefix
// the values share.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-enum-value-prefix.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "unknown :: cast(u32) (0)"), "the enum's name is dropped from its values");
    assert(contains(text, "rgba :: cast(u32) (1)"), "every value loses it");
    assert(contains(text, "LIGHT :: cast(u32) (0)"), "the shared prefix is dropped from the values of another enum");
    assert(!contains(text, "pixel_format_unknown :: cast"), "no value is declared with the enum's name");
}

// Ours: generator output for enum value prefix
//= exit 0
