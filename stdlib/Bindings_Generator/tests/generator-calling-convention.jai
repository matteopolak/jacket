// test: only(.LINUX,.MACOS)
// A function with a calling convention that Jai cannot name is left out, and a pointer to one is untyped, so nothing calls it as
// a C function and a record keeps its layout.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-calling-convention.h", #filepath));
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
        "plain :: (a: s32) -> s32 #c_call",
        "special_callback :: *void;",
        "callback: special_callback #align 8;",
        "after: s32;",
        "#assert(offset_of(holder, \"after\") == 8);",
    ] assert(contains(text, expected), "missing: %", expected);

    assert(!contains(text, "special ::") && !contains(text, "special_type"), "a function of another convention is left out");
    #if CPU == .X64 assert(!contains(text, "windows ::"), "a function of the Windows convention is left out");
}

// Ours: the generator's output for calling conventions other than C's
//= exit 0
