// test: only(.LINUX,.MACOS)
// A macro keeps its comments, before it or after it on its line. An enum value keeps the comment before it, and
// only a blank line of the header puts a blank line between values. A comment after a member stays on its line
// as text, however it is indented.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-value-comments.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "// The version: major * 1000 + minor\nVALUE_VERSION :: 1030;"), "a macro keeps the comment before it");
    assert(contains(text, "VALUE_LIMIT :: 12; // the largest count"), "a macro keeps the comment after it");
    assert(contains(text, "// Each part kept apart\n"), "an enum value keeps the comment before it");
    assert(contains(text, "// Parts shared\n"), "every enum value keeps it");
    assert(!contains(text, "VALUE_MODE_SEPARATE :: SEPARATE;\n\n"), "a comment line is not a blank line");
    assert(contains(text, "VALUE_MODE_SHARED :: SHARED;\n\n"), "a blank line of the header is kept");
    assert(contains(text, "CLAMPED :: cast(u32) (2); // clamped to zero"), "a value keeps the comment after it");
    first := find_index_from_left(text, "// Kept for old callers");

    assert(first >= 0 && find_index_from_left(text, "// Kept for old callers", first + 1) < 0, "a comment belongs to the first value after it only");
    assert(contains(text, "; // // bytes in the record\n"), "an indented comment after a member is text");
    assert(!contains(text, "```"), "no comment after a declaration is fenced as code");
}

// Ours: generator output for value comments
//= exit 0
