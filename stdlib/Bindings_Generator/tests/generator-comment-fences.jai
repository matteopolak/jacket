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

    // A run of rule characters that is a word at the start or the end of a line is a border; the title between is kept.
    assert(contains(text, "// Creation and destruction\ntitle_one_line: s32;"), "a title with stars on both sides");
    assert(contains(text, "// Creation and destruction\ntitle_tabs: s32;"), "borders and tabs around a title");
    assert(contains(text, "// Rule then text\nrule_both_sides: s32;"), "a rule on both sides of a title");
    assert(contains(text, "// Words separated by tabs.\ntab_words: s32;"), "tabs between words are one space and a rule-only line is dropped");

    // Runs shorter than three, and runs that are part of a word or code, are text.
    assert(contains(text, "// A pointer char **argv, a == b, and a -- b are text.\nshort_runs: s32;"), "two characters are not a rule");
    assert(contains(text, "// Run `char ***names` and list ----> arrows.\n//\n// ```c\n// char **argv = 0;\n// ```\ncode_stars: s32;"), "pointers in code and arrows stay");
    assert(contains(text, "// | ---- | ------- |"), "the rule row of a table stays");
    assert(contains(text, "// **Bold text** and AddFont*** functions.\nstars_in_words: s32;"), "bold and stars in a word stay");

    // No more than one empty line in a row, and none at either end of a comment, fenced code included.
    assert(contains(text, "// Blank lines\n//\n// stay single.\nblank_runs: s32;"), "empty lines collapse");
    assert(contains(text, "//     first();\n//\n//     second();\n// ```\nblank_runs_in_code: s32;"), "empty lines collapse in code");
    assert(contains(text, "\n// Only the text.\nblank_edges: s32;"), "empty lines at the edges of a comment are dropped");
    assert(!contains(text, "//\n//\n") && !contains(text, "\n\n\n") && !contains(text, "\t"), "no empty comment line twice, no empty line twice, no tab");
    assert(!begins_with(text, "\n") && !contains(text, "//\nint") && !contains(text, "\n//\n\n"), "no empty line at the start of the file or the edge of a comment");
}

// Ours: generator output for comment fences
//= exit 0
