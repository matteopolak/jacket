// test: only(.LINUX,.MACOS)
// A macro whose value is infinity or NaN is written as the bits of the float, `0h7FC00000`, which Jai reads.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-nonfinite-floats.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "NOT_A_NUMBER :: 0h7FC00000;"), "NAN is the bits of a float32 NaN");
    assert(contains(text, "UNBOUNDED :: 0h7F800000;"), "INFINITY is the bits of a float32 infinity");
    assert(contains(text, "HALF :: "), "a finite float is still a number");
}

// Ours: generator output for nonfinite floats
//= exit 0
