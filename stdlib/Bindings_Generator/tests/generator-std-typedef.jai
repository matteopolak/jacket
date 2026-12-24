// test: only(.LINUX,.MACOS)
// Ours: a header that uses names of the C++ library for numbers and pointers.
// The namespace `std` is not written, so such a name is the type it stands for.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-std-typedef.hpp", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(!builder.failed, "the header is written");
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "digits: s64"), "a signed size");
    assert(contains(text, "count: u64"), "an unsigned size");
    assert(!contains(text, "std."), "nothing names the namespace");
    assert(contains(text, "plain: s64"), "nor is the C name of a difference of addresses left undeclared");
}

//= exit 0
