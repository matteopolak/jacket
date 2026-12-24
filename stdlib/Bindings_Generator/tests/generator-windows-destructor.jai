// test: only(.LINUX,.MACOS)
// With Microsoft's C++ ABI a library defines a destructor as `??1`; `??_D` exists for classes with virtual bases alone.
#import "Basic";
#import "String";
W :: #import "Bindings_Generator"(TARGET_OS = .WINDOWS);

main :: () {
    for string.["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] check(it);
}

check :: (triple: string) {
    options: W.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-windows-destructor.hpp", #filepath));
    defer array_free(options.source_files);
    for string.["-x", "c++", "-target", triple] array_add(*options.extra_clang_arguments, it);

    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.log_stripped_declarations = false;
    builder, success := W.generate_bindings(options);

    defer free_buffers(*builder);
    assert(success && !builder.failed, "%: generation fails", triple);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "\"??0Gate@@QEAA@XZ\""), "%: the constructor's symbol", triple);
    assert(contains(text, "\"??1Gate@@QEAA@XZ\""), "%: the destructor's symbol", triple);
    assert(!contains(text, "??1Box"), "%: a template's destructor has no symbol", triple);
    assert(!contains(text, "Wing"), "%: a class with a virtual base is left out", triple);
}

// Ours: generator output for a destructor on Windows
//= exit 0
