// test: only(.LINUX,.MACOS)
// With `-nostdlibinc` the default system include paths leave out the headers of the machine running the generator,
// so a sysroot's headers are not mixed with the host's.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-include-guards.h", #filepath));
    array_add(*options.extra_clang_arguments, "-nostdlibinc");
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);

    normalized, ok := B.normalize_options(options);

    assert(ok, "the options normalize");

    for path: normalized.system_include_paths {
        print("%\n", path);
        assert(!ends_with(path, "/usr/include") && !ends_with(path, "/usr/local/include") && !begins_with(path, "/usr/include/"), "a host header directory is not searched");
    }
}

// Ours: generator output for nostdlibinc defaults
//= exit 0
