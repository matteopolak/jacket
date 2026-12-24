// test: only(.LINUX,.MACOS)
// Compilers write only the base-object constructor (`C2`) of an abstract class, which no program makes by itself.
#import "Basic";
#import "String";
#import "Bindings_Generator"(TARGET_OS = .LINUX);

main :: () {
    for string.["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        options: Generate_Bindings_Options;

        array_add(*options.source_files, tprint("%driven/generator-abstract-constructor.hpp", #filepath));
        for argument: string.["-x", "c++", "-target", it] array_add(*options.extra_clang_arguments, argument);

        options.add_generator_command = false;
        options.strip_flags = .FUNCTIONS_WITH_VALIST;
        options.log_stripped_declarations = false;
        builder, success := generate_bindings(options);

        assert(success && !builder.failed, "%: generation fails", it);
        text := builder_to_string(*builder);

        assert(contains(text, "_ZN5ShapeC2Ev\""), "%: the abstract class's constructor", it);
        assert(contains(text, "_ZN6SquareC1Ev\""), "%: the other class's constructor", it);
    }
}

// Ours: generator output for an abstract class
//= exit 0
