// test: only(.LINUX,.MACOS)
// A header read as C++ finds the C++ library, whose folders come before the C library's.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    for ([2] string).[.["-x", "c++"], .["-xc++", "-DUNUSED"]] {
        options: B.Generate_Bindings_Options;

        array_add(*options.source_files, tprint("%driven/generator-cpp-library-headers.hpp", #filepath));
        array_add(*options.extra_clang_arguments, ..it);

        defer array_free(options.source_files);
        defer array_free(options.extra_clang_arguments);

        options.generate_library_declarations = false;
        options.add_generator_command = false;
        builder, ok := B.generate_bindings(options);

        defer free_buffers(*builder);
        assert(ok, "a C++ header that includes the C++ library is read with %", it);
        text := builder_to_string(*builder);

        defer free(text);
        assert(contains(text, "Measure :: struct {"), "its record is declared");
    }
}

// Ours: generator output for a header that includes the C++ library
//= exit 0
