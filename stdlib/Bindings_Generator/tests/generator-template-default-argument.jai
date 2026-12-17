// test: only(.LINUX,.MACOS)
// A member of a template's instance has no value of its own, and a member of a template parameter's type keeps its value.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-template-default-argument.hpp", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "size: Size = 0;"), "a value for a member of a parameter's type is written as it is");
    assert(contains(text, "flags: SmallStack(s32, cast(s32) (3), u16)"), "the member names the template with its arguments");
    assert(!contains(text, "flags: SmallStack(s32, cast(s32) (3), u16) ="), "an argument of the member's type is not its value");
}

// Ours: generator output for template default argument
//= exit 0
