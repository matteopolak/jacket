// test: only(.LINUX,.MACOS)
// With `string_pair_overloads`, a function that takes a text as a pair of pointers (`text_begin` and `text_end`, or `text`
// and `text_end`) also takes it as a `string`, whose bounds are the pair. Pointers that are not such a pair are left alone.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-string-pairs.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.generate_library_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.string_pair_overloads = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "st_draw :: (x: s32, text: string) -> void {\n st_draw(x, text.data, text.data + text.count);\n}"), "the pair of `text_begin` and `text_end`");
    assert(contains(text, "st_measure :: (text: string, width: *float32) -> void {\n st_measure(text.data, text.data + text.count, width);\n}"), "the pair of `text` and `text_end`");
    assert(contains(text, "st_label :: (x: s32, text: string, flags: s32) -> void {"), "an argument after the pair stays");
    assert(!contains(text, "st_single :: (text: string"), "a pointer with no end has no overload");
    assert(!contains(text, "st_other :: (name: string"), "two pointers that are not a pair have none");
    assert(!contains(text, "st_mutable :: (text: string"), "a pair of mutable pointers has none");

    off: B.Generate_Bindings_Options;

    array_add(*off.source_files, tprint("%driven/generator-string-pairs.h", #filepath));
    defer array_free(off.source_files);
    off.add_generator_command = false;
    off.log_stripped_declarations = false;
    off.generate_library_declarations = false;
    off.strip_flags = .FUNCTIONS_WITH_VALIST;
    other := B.generate_bindings(off);

    defer free_buffers(*other);
    plain := builder_to_string(*other);

    defer free(plain);
    assert(!contains(plain, "text: string"), "the overloads are off by default");
}

// Ours: generator output for string pairs
//= exit 0
