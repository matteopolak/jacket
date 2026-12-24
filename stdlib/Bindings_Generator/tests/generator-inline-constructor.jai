// test: only(.LINUX,.MACOS)
// A constructor or destructor the header defines is bound by the symbol of a base's, which Clang writes for one it
// emits from a header; one the library defines is bound as a whole object's.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-inline-constructor.hpp", #filepath));
    defer array_free(options.source_files);
    for argument: string.["-x", "c++", "-target", "x86_64-unknown-linux-gnu"] array_add(*options.extra_clang_arguments, argument);

    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.strip_flags = 0;
    options.visitor = (declaration: *B.Declaration, _parent: *B.Declaration) -> B.Declaration_Visit_Result {
        if declaration.kind == .FUNCTION && !declaration.library declaration.library = *library;

        return .RECURSE;
    };

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "\"_ZN6InlineC2Ev\""), "the header's constructor");
    assert(contains(text, "\"_ZN6InlineD2Ev\""), "the header's destructor");
    assert(contains(text, "\"_ZN8DeclaredC1Ev\""), "the library's constructor");
}

library := B.Library_Info.{ identifier = "libinline" };

// Ours: generator output for inline constructor
//= exit 0
