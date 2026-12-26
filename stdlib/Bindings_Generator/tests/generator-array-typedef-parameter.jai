// test: only(.LINUX,.MACOS)
// A parameter whose type is a typedef of an array is a pointer to the array, as C passes it. A field and a variable hold the array.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-array-typedef-parameter.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.generate_library_declarations = false;
    options.strip_flags = 0;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    for expected: string.[
        "mat4 :: [16] float32;",
        "set_matrix :: (m: *mat4) -> void",
        "read_matrix :: (m: *mat4) -> void",
        "alias :: (m: *transform) -> void",
        "jump :: (state: *jump_state) -> s32",
        "numbers :: *s32;",
        "unsized :: (list: numbers) -> void",
        "already_pointer :: (m: *mat4) -> void",
        "on_matrix :: #type (m: *mat4, count: s32) -> void #c_call;",
        "call: (m: *mat4) -> void #c_call",
        "matrix: mat4;",
        "unnamed :: (call: (m: *mat4) -> void #c_call, unknown1: *mat4) -> void",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: the generator's output for parameters of typedef'd array types
//= exit 0
