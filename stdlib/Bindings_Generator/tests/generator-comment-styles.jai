// test: only(.LINUX,.MACOS)
// The comment conventions of Doxygen's chapter on documenting code, the Google C++ style guide and LLVM's coding
// standards, each written in a small header: trailing markers, parameter comments, banners, display switches and the
// blocks a Markdown reader needs to see as blocks.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-comment-styles.h", #filepath));
    defer array_free(options.source_files);
    options.strip_flags = 0;
    options.generate_library_declarations = false;
    options.generate_compile_time_struct_checks = false;
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    // `/**<` and `/*!<` after a member: the `<` points at the member and is not part of the text.
    assert(contains(text, "b: s32; // after b") && contains(text, "c: s32; // after c") && contains(text, "d: s32; // after d"), "trailing markers of a struct member");
    assert(contains(text, "A :: cast(u32) (0); // mode a") && contains(text, "B :: cast(u32) (1); // mode b"), "trailing markers of an enum value");
    assert(!contains(text, "// <"), "no marker is left in a comment");

    // A comment after a parameter documents it in the list of the function's parameters, before `Returns`.
    assert(contains(text, "// Inline parameter docs.\n//\n// - v: the first value.\n// - out: (output) the result.\n// - plain: the plain one.\n//\n// Returns the sum\ninline_params ::"), "parameter comments are listed, with their direction");
    assert(contains(text, "// Both kinds: the function's own tags and a parameter comment.\n//\n// - one: (input and output) the state.\nboth_params ::"), "a parameter comment of a function that has no tags");

    // LLVM's file header names the project and its license: it is a license block, which is not documentation.
    assert(!contains(text, "Apache") && !contains(text, "LLVM Project") && !contains(text, "SPDX"), "an LLVM license banner is dropped");
    assert(contains(text, "\nllvm_after_boxed_banner ::") && contains(text, "\nllvm_after_slash_banner ::"), "the declarations under the banners have no comment");

    // `@name Title` names a group, as `\name` does; the title is not text of the next declaration.
    assert(contains(text, "// Member in a group.\nin_name_group ::") && !contains(text, "@name") && !contains(text, "Group A"), "a group name is dropped");

    // Display switches and commands that include a file or change how Doxygen draws a page have nothing to say here.
    assert(contains(text, "// Visibility and display switches.\n// After the switches.\nswitches ::"), "switches, includes and an empty \\sa are dropped");

    // `\htmlonly` and the other format blocks are for one output format: they go, with what is inside.
    assert(contains(text, "// Blocks for other formats.\n// Kept after them.\nformat_blocks ::"), "a block for one output format is dropped");

    // Diagrams are fenced with the language that draws them.
    assert(contains(text, "// Diagrams.\n//\n// ```plantuml\n// A -> B\n// ```\n//\n// ```dot\n// digraph { a -> b }\n// ```\n//\n// ```msc\n// a,b;\n// ```\ndiagrams ::"), "diagrams are fenced");

    // `\xrefitem` is a labelled paragraph; an image is its caption, because its file is not part of the output.
    assert(contains(text, "// Cross-reference lists.\n//\n// **Todo:** Handle the error.\n//\n// A caption.\nxref ::"), "\\xrefitem and \\image");

    // A name list documents each name; formulas are code, `\$` is a dollar, `\n` is a space, and a quoted title of `\ref`
    // is what the reader sees, with the name it points at.
    assert(contains(text, "// Inline commands.\n//\n// - x, y: the coordinates.\n//\n// A formula `x^2` and `y = x`, a cost of $5, a reference the group member ([in_name_group]),\n// :smile:, a citation `knuth`, first second.\ninline_cmds ::"), "\\param with two names, \\f, \\$, \\ref with a title, \\emoji, \\cite and \\n");

    // LLVM writes `\code` examples three spaces in and `\param [out]` with a space: the fence keeps what is indented past the rest.
    assert(contains(text, "// Typical usage:\n//\n// ```c\n// fooBar(false, \"quux\", Res);\n//   indented more\n// ```\n//\n// - Result: (output) filled with bar sequence on foo success.\n//\n// Returns true on success.\nllvm_style ::"), "LLVM's documentation comment");

    // Google's style: code written under a line that ends in a colon, with no empty line, and the to-do lines of that style.
    assert(contains(text, "// Returns an iterator, positioned at the first entry lexically greater than or equal to\n// `start_word`.\n//\n// This method is equivalent to:\n//\n// ```c\n// std::unique_ptr<Iterator> iter = table->NewIterator();\n// iter->Seek(start_word);\n// return iter;\n// ```\n//\n// Names in sentences: Called with: a word or two\n//\n// **To do (user@example.com):** Use a cache here.\n//\n// **To do:** later.\n//\n// **Deprecated:** use `google_fn()` instead.\n//\n// **Fix:** broken on empty tables.\ngoogle_fn ::"), "Google's code after a colon, and its TODO and Deprecated lines");

    // Markdown's tables and headings are blocks, one line each.
    assert(contains(text, "// Markdown blocks.\n//\n// | a | b |\n// |---|---|\n// | 1 | 2 |\n//\n// # Heading\n// Text under the heading.\n//\n// ## Html heading\n// Copyright \xc2\xa9 2020 and a space \xe2\x80\x94 and a dash.\nmarkdown_blocks ::"), "tables, headings, <h2> and entities");
}

// Ours: generator output for comment styles
//= exit 0
