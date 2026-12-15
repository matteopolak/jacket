// A C++ record with a base that has no virtual functions is generated: the base is a member when the derived fields start after it, and its fields are repeated when they start inside its padding.
#import "Basic";
#import "Extensions/Environment";
#import "File";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%bindings-plain-base.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++17");
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    path := output_path("developer-tools-plain-base-generated.jai");

    assert(B.generate_bindings(options, path, log_results = false));

    text, ok := read_entire_file(path);

    defer free(text);
    assert(ok);
    assert(contains(text, "PlainDerived :: struct"));
    assert(contains(text, "#as using plainbase: PlainBase"));
    assert(contains(text, "second: s32;") && contains(text, "third: u8;"));
    // `PlainLeaf` starts inside the padding that ends `PlainDerived`, so it repeats the fields instead.
    assert(contains(text, "fourth: s16;") && !contains(text, "using plainderived"));
    assert(contains(text, "TailDerived :: struct") && contains(text, "inside: u8;"));
    print("ok\n");
}
