// test: only(.LINUX,.MACOS)
// A line of a comment that only fences it off, such as `/*-----` or `/*******` and the rule closing it, is dropped, so it
// is not joined to the text next to it. The stars down the right edge of a box and the indentation of its title go too.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-comment-fences.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "// Fenced block\nfenced_dashes: s32;"), "dash fences are dropped");
    assert(contains(text, "// Heading\nfenced_equals: s32;"), "equals fences are dropped");
    assert(contains(text, "// Stars\nfenced_stars: s32;"), "star fences are dropped");
    assert(contains(text, "// Three stars\nfenced_short: s32;"), "a short star fence is dropped");
    assert(contains(text, "// Simple Functions\nfenced_title: s32;"), "the fence of a section title is dropped");
    assert(contains(text, "// Streaming Functions\nfenced_title_line: s32;"), "the fence around a title on one line is dropped");
    assert(contains(text, "fenced_title_line: s32;\nfence_only: s32;"), "a comment that is only a fence leaves no empty comment");
    assert(contains(text, "// Mentions char * at the end of a line, * and *** inside the text.\nkept_stars: s32;"), "stars inside text are kept");
    assert(contains(text, "// Boxed Title\nboxed_title: s32;"), "a title centered in a box is plain text");
    assert(contains(text, "// Text wrapped inside a box ends with the box's edge, which is not part of it.\nboxed_text: s32;"), "the right edge of a box is dropped");
    assert(contains(text, "// A list item - with a dash and ---- inside the sentence.\nkept_inline: s32;"), "dashes inside text are kept");
}

// Ours: generator output for comment fences
//= exit 0
