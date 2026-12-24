// test: only(.LINUX,.MACOS)
// With `bind_type_macros`, a macro that is another name for a C type is a name for the Jai type. A macro that is only a
// part of a type, or whose name is one of Jai's own, is left out.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

generate :: (bind: bool) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-type-macros.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.bind_type_macros = bind;

    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    print("%\n", text);

    return text;
}

main :: () {
    text := generate(true);

    defer free(text);
    assert(contains(text, "// What a call reports.\nStatus :: s32;"), "the macro keeps its comment");
    assert(contains(text, "\nTruth :: u8;"));
    assert(contains(text, "\nHandle :: *Handle_Record;"));
    assert(contains(text, "\nCell :: Word;"));
    assert(contains(text, "\nLIMIT :: 12;"), "a macro with a value stays a constant");
    for string.["s32 ::", "READ_ONLY", "PLAIN_STRUCT"] assert(!contains(text, it), "% is not a type", it);

    without := generate(false);

    defer free(without);
    assert(!contains(without, "Status ::"));
}

// Ours: generator output for macros that name types
//= exit 0
