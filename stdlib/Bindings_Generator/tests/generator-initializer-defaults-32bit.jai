// test: only(.LINUX,.MACOS)
// A record nested in an initializer macro takes its unsigned values as its own members' types: on a 32-bit
// target `size_t` is 32 bits wide, so the value written for it is too.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-initializer-defaults-32bit.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "--target=wasm32-unknown-unknown");
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.member_defaults_from_initializer_macros = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "length: u32"), "size_t is 32 bits on this target");
    assert(contains(text, "queue: Queue = "), "the nested record takes its own macro's values");
    assert(!contains(text, "cast(u64)"), "the nested value is written as the member's type, not as a 64-bit integer");
}

// Ours: generator output for initializer defaults on a 32-bit target
//= exit 0
