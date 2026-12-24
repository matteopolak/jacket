// test: only(.LINUX,.MACOS)
// `Basic`, which has the 128-bit integers, is imported only when a declaration that is written uses one.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    for used: bool.[false, true] {
        options: B.Generate_Bindings_Options;

        array_add(*options.source_files, tprint("%driven/generator-wide-integer-import.h", #filepath));
        array_add(*options.extra_clang_arguments, tprint("-isystem%driven/wide-integer-system", #filepath));
        if used array_add(*options.extra_clang_arguments, "-DUSE_WIDE");

        defer array_free(options.source_files);
        defer array_free(options.extra_clang_arguments);

        options.add_generator_command = false;
        builder := B.generate_bindings(options);

        defer free_buffers(*builder);
        text := builder_to_string(*builder);

        defer free(text);
        assert(contains(text, "plain :: struct {"), text);
        assert(contains(text, "U128") == used, text);
        assert(contains(text, "#import \"Basic\";") == used, "the import follows the use:\n%", text);
    }
}

// Ours: generator output for a header that names a 128-bit integer
//= exit 0
