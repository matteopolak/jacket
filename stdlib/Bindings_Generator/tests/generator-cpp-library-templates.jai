// test: only(.LINUX,.MACOS)
// The templates of the C++ library are not read into the model: a header that includes them needs only what it names.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-cpp-library-templates.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++20");

    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);

    options.generate_library_declarations = false;
    options.add_generator_command = false;
    builder, ok := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(ok, "a header that includes the C++ library's templates is read");
    text := builder_to_string(*builder);

    defer free(text);
    assert(contains(text, "Button :: struct {"), text);
    assert(contains(text, "width: s32"), text);
    assert(contains(text, "id: u64"), text);
    assert(!contains(text, "std"), "nothing of the C++ library is written:\n%", text);
}

// Ours: generator output for a header that includes the C++ library's templates
//= exit 0
