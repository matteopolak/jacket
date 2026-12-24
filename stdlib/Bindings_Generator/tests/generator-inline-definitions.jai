// test: only(.LINUX,.MACOS)
// The library of a C++ header has no symbol for a function the header defines inline. `generate_inline_definitions` writes
// a source that uses each one the bindings name, and a deleted function is not bound.
#import "Basic";
#import "Extensions/System";
#import "File";
#import "Process";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-inline-definitions.h", #filepath));
    defer array_free(options.source_files);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "shape_ok ::"), "an inline function is bound");
    assert(!contains(text, "shape_removed"), "a deleted function is not");
    assert(!contains(text, "C1ERKS0_"), "nor is a deleted constructor");

    path := output_path("generator-inline-definitions.cpp");

    options.header = "#include \"generator-inline-definitions.h\"";
    assert(!B.generate_inline_definitions(options, path), "the procedure needs a name");
    options.inline_definitions_name = "shape_inline_definitions";
    assert(B.generate_inline_definitions(options, path));
    source, found := read_entire_file(path);

    defer free(source);
    print("%\n", source);
    assert(found);

    linked := B.generate_bindings(options);

    defer free_buffers(*linked);
    linked_text := builder_to_string(*linked);

    defer free(linked_text);
    assert(contains(linked_text, "area ::"), "a function the library defines is bound");
    assert(!contains(linked_text, "guarded ::"), "a protected inline function is not");
    assert(!contains(linked_text, "shape_own ::"), "nor is a static one");

    for string.[
        "void shape_inline_definitions(void *at) {",
        "Jai_Function<bool, Shape_Status>::keep(&shape_ok);",
        "Jai_Function<int, int>::keep(&shape_twice);",
        "Jai_Function<float, float>::keep(&shape_twice);",
        // A constructor and a destructor are called in an exported wrapper.
        "::new (Jai_Place{ self }) geometry::Point();",
        "::new (Jai_Place{ self }) geometry::Point(a0);",
        "->Jai_Class::~Jai_Class();",
        "Jai_Method<geometry::Point, int>::keep_const(&geometry::Point::sum);",
        "Jai_Function<int>::keep(&geometry::Point::dimensions);",
        "Jai_Method<geometry::Point, int>::keep(&geometry::Point::sides);",
    ] assert(contains(source, it), "the source lacks: %", it);

    // The compiler takes the source, array parameters included.
    compiled := run_command("c++", "-std=c++17", "-c", "-Wall", "-Werror", "-I", tprint("%driven", #filepath), "-o", output_path("generator-inline-definitions.o"), path);

    assert(compiled.type == .EXITED && compiled.exit_code == 0, "the source does not compile");

    for string.["shape_count", "shape_own", "area", "faces", "guarded"] assert(!contains(source, it), "the source has: %", it);
}

// Ours: generator output for inline definitions
//= exit 0
