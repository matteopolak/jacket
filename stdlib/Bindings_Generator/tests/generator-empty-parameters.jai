// test: only(.LINUX,.MACOS)
// C's `f()` says nothing about the parameters. It is bound as taking none, not as variadic.
#import "Basic";
#import "String";
#import "Bindings_Generator";

main :: () {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-empty-parameters.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;

    builder, success := generate_bindings(options);
    text := builder_to_string(*builder);

    print("%\n", text);
    assert(success);

    for string.[
        "\nplain :: () -> s32 #c_call",
        "\nHandler :: #type () -> s32 #c_call;",
        "run: () -> s32 #c_call",
        "\nvariadic :: (format: *u8, varargs_0: ..Any) -> s32",
    ] assert(contains(text, it), "missing %", it);
}

// Ours: generator output for empty parameters
//= exit 0
