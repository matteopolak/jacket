// test: only(.LINUX,.MACOS)
// The comments of real headers (SDL3 and SDL2 Doxygen, WebGPU, FreeType's docmaker, LZ4, Curl, Vulkan) become one
// Markdown style: the summary first, the parameters as a list, `Returns ...`, a labelled paragraph for each note,
// warning, deprecation, version and thread-safety line, one `See also:` line of links, fenced code, code font for
// identifiers and `\c`, and no license text.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-comment-markdown.h", #filepath));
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

    // The summary, a paragraph, a list, parameters, `Returns`, labelled lines, and one line of links.
    assert(contains(text, "// Create a window with the specified dimensions and flags.\n//\n// If you intend to use this window with an [SDL_Renderer], you should use\n// [SDL_CreateWindowAndRenderer] instead of this function, to avoid window flicker.\n//\n// `flags` may be any of the following OR'd together:\n//\n// - `SDL_WINDOW_HIGH_PIXEL_DENSITY`: window uses high pixel density back buffer if possible\n// - `SDL_WINDOW_MOUSE_CAPTURE`: window has mouse captured (unrelated to `MOUSE_GRABBED`)\n//\n// - title: the title of the window, in UTF-8 encoding.\n// - w: the width of the window.\n// - h: the height of the window.\n//\n// Returns the window that was created or NULL on failure; call `SDL_GetError()` for more\n// information.\n//\n// **Thread safety:** This function should only be called on the main thread.\n//\n// **Since:** This function is available since SDL 3.2.0.\n//\n// See also: [SDL_CreateWindowAndRenderer], `SDL_CreatePopupWindow`, [SDL_DestroyWindow]\nSDL_CreateWindow ::"), "an SDL3 function comment is one Markdown doc");

    assert(contains(text, "// Calling this function will replace any previous error message that was set.\n//\n// - fmt: a `printf()`-style message format string.\n// - ...: additional parameters matching % tokens in the `fmt` string, if any.\n//\n// Returns always -1.\n//\n// **Since:** This function is available since SDL 2.0.0.\n//\n// See also: `SDL_ClearError`, `SDL_GetError`\nSDL_SetError ::"), "a parameter that continues on a second line stays one item, and \\sa lines are one line of links");

    assert(contains(text, "// Query the size of a window.\n//\n// Doxygen style, as in older SDL: `w` and `h` are set only when not NULL. See [SDL_Window].\n//\n// - window: the window to query.\n// - w: (output) a pointer filled in with the width, may be NULL.\n//\n// Returns 0 on success.\n//\n// **Note:** The size is in screen coordinates.\n//\n// **Warning:** Do not call this from a signal handler.\n//\n// **Deprecated:** Use `SDL_GetWindowSizeInPixels()` instead.\nSDL_GetWindowSize ::"), "brief, \\c, \\ref, [out], \\return, \\note, \\warning and \\deprecated");

    assert(contains(text, "// This is an `OutputString`.\n//\n// The `INIT` macro sets this to `WGPU_STRING_VIEW_INIT`.\nwgpu_string_view"), "\\ref and @ref name what they refer to in code font when nothing is bound under that name");
    assert(contains(text, "// Proc pointer type for [SDL_GetWindowSize]:\n// > See [SDL_GetWindowSize].\nSDL_ProcGetWindowSize ::"), "@copydoc points at its source, and a quote stays its own paragraph");

    // FreeType's docmaker: `@tag:` with a colon, `name ::` entries, and `@Name` references inside the text.
    assert(contains(text, "// Initialize a new FreeType library object. The set of modules that are registered by this function\n// is determined at build time.\n//\n// - alibrary: (output) A handle to a new library object.\n//\n// Returns FreeType error code. 0~means success.\n//\n// **Note:** In case you want to provide your own memory allocating routines, use\n// [SDL_DestroyWindow] instead, followed by a call to [SDL_CreateWindow] and [SDL_GetWindowSize].\nFT_Init_FreeType ::"), "docmaker tags, entries and references");
    assert(!contains(text, "@FT_") && !contains(text, "// description:") && !contains(text, "// note:"), "no docmaker tag name is left in the text");

    // LZ4: `@return :` with a space before the colon.
    assert(contains(text, "// Compresses 'srcSize' bytes from buffer 'src' into already allocated 'dst' buffer of size\n// 'dstCapacity'.\n//\n// Returns the number of bytes written into buffer 'dst' (necessarily <= dstCapacity) or 0 if\n// compression fails\n//\n// **Note:** This function is protected against buffer overflow scenarios.\nLZ4_compress_default ::"), "a colon after a tag is not part of the text");

    // Curl: a man page's words stay; a bound name is a link, and a comment never links to the declaration it is above.
    assert(contains(text, "// NAME `curl_easy_ssls_export()`\n//\n// DESCRIPTION\n//\n// The `curl_easy_ssls_export` function iterates over all SSL sessions stored in the easy handle (or\n// underlying share) and invokes the passed callback. Compare [SDL_GetWindowSize] for a bound name.\ncurl_easy_ssls_export ::"), "a bound name is a link, even in a man page's words, except the declaration's own");

    assert(contains(text, "// `VK_VERSION_1_0` is a preprocessor guard. Do not pass it to API calls.\nVK_VERSION_1_0 ::"), "a macro named in its own comment is code");
    assert(!contains(text, "Permission is granted") && !contains(text, "Simple DirectMedia") && !contains(text, "Sam Lantinga"), "license text is dropped");
    assert(contains(text, "\nafter_license ::"), "the declaration after the license is kept, with no empty comment above it");

    assert(contains(text, "// Query data.\n//\n// ```c\n// SDL_Window *window = SDL_CreateWindow(\"x\", 1, 2);\n// ```\n//\n// ```text\n// +-----+\n// | box |\n// +-----+\n// ```\n//\n// **Bold** and *italic* and `code` next line.\ndoxygen_blocks ::"), "\\code and \\verbatim are fenced with a language, and HTML tags are Markdown");
    assert(contains(text, "a: s32 #align 4; // The `a` value.") && contains(text, "b: s32; // The width of the `window`."), "trailing member comments get inline code too");

    // Square brackets of a header are notes, not links; real links and indexing are left alone.
    assert(contains(text, "// `[Internal]` use only; the shader's output can include a float with the `[[point_size]]`\n// decorator, and `[[buffer(14)]]`. See [the manual](https://example.org/manual) for a[i] and [0].\nbracketed ::"), "bracketed notes and attributes are code");

    assert(contains(text, "// Doxygen lists and paragraphs.\n//\n// **Example**\n//\n// Call it twice.\n//\n// - first item\n// - second item\n//\n// - Returns `0`: on success.\n// - Returns `-1`: when the window is gone.\n//\n// See also: [SDL_Window] for the type\ndoxygen_more ::"), "\\par, \\li and \\retval");

    assert(contains(text, "// **Notes:**\n//\n// ```c\n//     int x = 1;\n//     x += 2;\n// ```\n//\n// 1. First step\n// 2. Second step, which has enough words in it that it wraps past the width of the line it is\n//    written on and goes on\n// - a star bullet\nmarkdown_more ::"), "indented code is fenced as C, a numbered item wraps under its text, and a star bullet is a dash");

    // LZ4 lists its arguments as `@name :` and `name : text`, and notes as `Note 1 :`.
    assert(contains(text, "// - compressedSize: is the exact complete size of the compressed block.\n// - dstCapacity: is the size of destination buffer (which must be already allocated), presumed an\n//   upper bound of decompressed size.\n//\n// Returns the number of bytes decompressed into destination buffer (necessarily <= dstCapacity) If\n// destination buffer is not large enough, decoding will stop and output an error code (negative\n// value).\n//\n// **Note 1:** This function is protected against malicious data packets : it will never writes\n// outside 'dst' buffer, nor read outside 'source' buffer.\nLZ4_decompress_safe ::"), "an entry named with @ and a colon, and a note with a number");
    assert(contains(text, "// Provides the maximum size that LZ4 compression may output in a \"worst case\" scenario.\n//\n// - inputSize: max supported value is `LZ4_MAX_INPUT_SIZE`\n//\n// Returns maximum output size in a \"worst case\" scenario or 0, if input size is incorrect (too\n// large or negative)\nLZ4_compressBound ::"), "a `name : text` line indented under prose is a list item, and `return :` is the return value");

    // Kernel-doc: `@field: text`.
    assert(contains(text, "// struct `acrn_mmio_request` - Info of a MMIO I/O request\n//\n// - direction: Access direction of this request (`ACRN_IOREQ_DIR_*`)\n// - reserved: Reserved for alignment and should be 0\nacrn_mmio_request ::"), "kernel-doc `@field:` lines are list items, and `NAME_*` is one name");

    // Curl: an indented word and a colon that ends a sentence is prose, not an entry.
    assert(contains(text, "// The numeric version number is also available \"in parts\" by using these defines:\nPARTS_MAJOR ::"), "a sentence that wraps onto an indented `word:` stays one paragraph");

    // WebGPU `[text](@ref name)` and a call with arguments must not be Markdown links.
    assert(contains(text, "// If set to Undefined, defaults ([LZ4_compressBound]) to one. Succeeds if dstCapacity >=\n// `LZ4_compressBound(srcSize)`.\nref_link_decl ::"), "an @ref link keeps its text, and a call with arguments is code");

    // A macro the output binds is a link: `[LINK_LIMIT]`; an enum value or a name it does not bind is code.
    assert(contains(text, "// Holds at most [LINK_LIMIT] items, in `LINK_MODE_SLOW` or `LINK_MODE_FAST`; `LINK_UNKNOWN` is not\n// bound.\nlink_use ::"), "a bound macro is a link, an enum value is code");
    assert(contains(text, "// `LINK_OTHER` is the name of the macro this comment is above; [LINK_LIMIT] is another one.\nLINK_OTHER ::"), "a macro does not link to itself");

    // Android's HTML and Javadoc: links, entities, `<pre>` blocks and lists, nested ones indented.
    assert(contains(text, "// Compute stuff with a [LINK_LIMIT] or `buf[0]`, see [link_use] and [the\n// docs](https://example.org/doc) or a page. Use <stdio.h> & more.\n//\n// Example:\n//\n// ```c\n// int x = 1 < 2;\n// ```\n//\n// The following is true:\n//\n// - First\n//   - nested\n// - Second\n//\n// Afterwards the call will return a value, with the [LINK_LIMIT] cap and the ISO_IEC_23008-3 name.\nhtml_blocks ::"), "{@link}, {@code}, <a>, entities, <pre>, <ul> and a tag in a sentence");

    // HeaderDoc, a group name, a bracketed title, Core Foundation's availability list and a banner of slashes.
    assert(contains(text, "// `[BETA API]` Headline.\n//\n// Atomic OR of two values.\n//\n// The cast ([link_mode])0 is plain.\n//\n// Returns the original value.\nheaderdoc ::"), "@abstract, @discussion and @result, no `\\name` line, a title in brackets, and a word that ends at its parenthesis");
    assert(contains(text, "// - mode: The mode.\n//\n// More about the mode.\n//\n// Returns Whether it worked.\ndocmaker_entries ::"), "indented sentences under an entry are a paragraph, not code");
    assert(contains(text, "// Availability:\n//\n// - Mac OS X: in version 10.6 and later\n// - CarbonLib: not available\n// - Non-Carbon CFM: not available\navailability ::"), "entry names of several capitalized words");
    assert(contains(text, "// Slash banner\nslash_banner ::"), "a line of slashes is a banner");

    // GNU's `name' quotes are code, an HTML table is rows of text, and a tag that repeats `Returns` is written once.
    assert(contains(text, "// Takes the `name` of a thing, which `float power=1.0f` is not.\n//\n// ```text\n// Target | Use\n// PRIV |  | Preview & record.\n// ```\n//\n// Returns true on success.\ntables_and_quotes ::"), "GNU quotes, a table and a repeated Returns");

    // The rest of Doxygen's block commands: exceptions, labels, dropped lines and the inline link.
    assert(contains(text, "// Throws things.\n//\n// - Throws `link_error`: when it fails\n//\n// **Important:** Mind this.\n//\n// **Invariant:** Always true.\n// See [link_use] and [link_use].\ndoxygen_rest ::"), "\\throws, \\important, \\invariant, \\anchor, \\internal, \\link and \\copybrief");

    // A bracket with a space inside is no link.
    assert(contains(text, "// Does not compile \"\\[ `__restrict`]\" by itself.\nspaced_bracket ::"), "a bracket with a space after it is escaped");

    // A space inside <code> is outside the code span, and an article after `Returns` is in lower case.
    assert(contains(text, "// Holds when `==` [LINK_LIMIT] is true.\n//\n// Returns the given value, or `0`.\narticle_and_code ::"), "code tags keep their spaces out, and Returns lowers its article");

    // A link to a page or an anchor of a wiki has no file in the output: its text stays. An address stays a link.
    assert(contains(text, "// Pick a layout (see the channels of audio), a `link_use` call, the Remarks, and the\n// [manual](https://example.org/manual).\nwiki_links ::"), "relative links keep their text only");

    // Inside an enum, a macro is named in code: the doc of a value does not find it.
    assert(contains(text, "// Below `LINK_LIMIT`, which is a macro.\n FIRST ::"), "a macro in an enum value's comment is code");
}

// Ours: generator output for comment markdown
//= exit 0
