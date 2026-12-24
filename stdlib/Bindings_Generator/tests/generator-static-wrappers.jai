// test: only(.LINUX,.MACOS)
// With `static_wrapper_prefix`, the functions a header defines `static` are bound to wrapper symbols named for
// them, and `generate_static_wrappers` writes the C source that exports each one.
#import "Basic";
#import "Extensions/System";
#import "File";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-static-wrappers.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.static_wrapper_prefix = "JAI_";
    options.static_wrapper_specifiers = "EXPORT";
    options.static_wrapper_convention = "CALL";

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "point_sum :: (a: *Point, scale: Flags32) -> s32 #c_call #foreign __UnknownLib \"JAI_point_sum\";"), "a static function binds to its wrapper");
    assert(contains(text, "point_clear :: (p: *Point) -> void #c_call #foreign __UnknownLib \"JAI_point_clear\";"), "a function with no result binds to its wrapper");
    assert(contains(text, "point_origin :: () -> Point #c_call #foreign __UnknownLib \"JAI_point_origin\";"), "a function that returns a record binds to its wrapper");
    assert(contains(text, "point_count :: () -> s32 #c_call #foreign __UnknownLib;"), "a function with a symbol keeps it");

    path := output_path("generator-static-wrappers.c");

    options.header = "#include \"generator-static-wrappers.h\"";
    assert(B.generate_static_wrappers(options, path));
    source, found := read_entire_file(path);

    defer free(source);
    print("%\n", source);
    assert(found);
    assert(contains(source, "#include \"generator-static-wrappers.h\""), "the wrappers include the header");
    assert(contains(source, "EXPORT int CALL JAI_point_sum(const Point *a, Flags32 scale) { return point_sum(a, scale); }"), "a wrapper calls its function");
    assert(contains(source, "EXPORT void CALL JAI_point_clear(Point *p) { point_clear(p); }"), "a function with no result is called as a statement");
    assert(contains(source, "EXPORT Point CALL JAI_point_origin(void) { return point_origin(); }"), "a function with no parameters takes void");
    assert(!contains(source, "point_count"), "a function with a symbol has no wrapper");

    for string.[
        "EXPORT int CALL JAI_first_of(const int v[3]) { return first_of(v); }",
        "EXPORT float CALL JAI_trace(float m[2][2]) { return trace(m); }",
        "EXPORT int CALL JAI_row_sum(int (*rows)[3], int (**more)[3]) { return row_sum(rows, more); }",
        "EXPORT int CALL JAI_apply(int (*callback)(int, int (*)(int)), Callback last) { return apply(callback, last); }",
        "EXPORT int CALL JAI_apply_all(int (*const callbacks[2])(int), int value) { return apply_all(callbacks, value); }",
        "EXPORT int (*CALL JAI_chosen(int which))(int) { return chosen(which); }",
    ] assert(contains(source, it), "missing %", it);
}

// Ours: generator output for static wrappers
//= exit 0
