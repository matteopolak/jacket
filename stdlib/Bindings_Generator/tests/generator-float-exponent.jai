// test: only(.LINUX,.MACOS)
// A float constant whose shortest spelling is a whole number with an exponent is written with a fraction, which Jai requires before the exponent.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-float-exponent.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(!contains(text, "5e-324"), "no exponent follows a bare integer");
    assert(contains(text, "TINY ::"), "the constant is written");
    assert(contains(text, "PLAIN :: 2.5"), "a plain float is unchanged");
}

// Ours: generator output for float exponent
//= exit 0
