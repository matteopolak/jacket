// test: only(.LINUX,.MACOS)
// A default argument or initializer whose value depends on a cast or on C's integer types is that value.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-default-arithmetic.hpp", #filepath));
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
        "third: float32 = cast(float32) (0.3333333432674408)",
        "quarter: float64 = cast(float64) (0.25)",
        "half: u64 = cast(u64) (9223372036854775807)",
        "low: u8 = cast(u8) (44)",
        "whole: s32 = cast(s32) (1)",
        "all: u32 = cast(u32) (4294967295)",
        "chosen: s32 = cast(s32) (2)",
        "off := false",
        "flags: u32 = ((1 << 4) | 2)",
        "ratio: float32 = (60 / 1.001)",
        "divided: s32 = (7 / 2)",
        "LARGEST: u64 : cast(u64) (9223372036854775807);",
        "THIRD: float32 : cast(float32) (0.3333333432674408);",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: the generator's output for default arguments and initializers that depend on C's types
//= exit 0
