// test: only(.LINUX,.MACOS)
// A macro that casts an integer constant to a pointer type is bound as that pointer constant.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-pointer-macro.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "FAILED_MAPPING :: cast,trunc(*void) -1"), "a pointer made from -1 keeps all its bits");
    assert(contains(text, "NO_HANDLER :: cast(*void) 0x0"), "a null function pointer is a null pointer");
    assert(contains(text, "BAD_HANDLER :: cast,trunc(*void) -1"), "a function pointer made from -1 keeps all its bits");
    assert(contains(text, "NO_HANDLE :: cast,trunc(*Handle__) -1"), "a pointer typedef made from -1 keeps all its bits");
    assert(contains(text, "ROOT_KEY :: cast(*Handle__)  cast,trunc(u64) ((cast,trunc(s32) 0x80000001))"), "a pointer made through a 32-bit integer cast of a large constant wraps it");
}

// Ours: generator output for pointer macro
//= exit 0
