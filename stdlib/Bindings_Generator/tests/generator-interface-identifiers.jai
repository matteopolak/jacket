// test: only(.LINUX,.MACOS)
// A record with a `uuid` has the value of `__uuidof` as the constant `<name>_UID`.
#import "Basic";
#import "String";
#import "Bindings_Generator";

main :: () {
    for string.["x86_64-pc-windows-msvc", "x86_64-w64-windows-gnu"] {
        options: Generate_Bindings_Options;

        array_add(*options.source_files, tprint("%driven/generator-interface-identifiers.hpp", #filepath));
        for argument: string.["-x", "c++", "-fms-extensions", "-target", it] array_add(*options.extra_clang_arguments, argument);

        options.add_generator_command = false;
        options.strip_flags = .FUNCTIONS_WITH_VALIST;
        options.log_stripped_declarations = false;
        builder, success := generate_bindings(options);

        assert(success && !builder.failed, "%: generation fails", it);
        text := builder_to_string(*builder);

        print("%\n", text);
        assert(contains(text, "IBlob_UID: GUID : .{2342910728, 20885, 16610, .[172, 88, 13, 152, 156, 58, 1, 2]};"), "%", it);
        assert(contains(text, "IBase_UID: GUID : .{0, 0, 0, .[192, 0, 0, 0, 0, 0, 0, 70]};"), "%", it);
        assert(!contains(text, "Plain_UID"), "%: a record without a uuid", it);
    }
}

// Ours: generator output for interfaces with a uuid
//= exit 0
