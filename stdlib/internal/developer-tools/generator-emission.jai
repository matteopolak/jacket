#scope_module
#import "Basic";
#import "String";
GE_Basic :: #import "Basic";
GE_Format :: #import "Extensions/Jai_Format";
GE_File :: #import "File";
GE_Pool :: #import "Pool";

ge_prepend_comment :: (comment: *Notes.Note, text: string) {
    assert(comment != null, "Bindings_Generator: null comment destination");
    if !text.count return;

    if !comment.text.count {
        comment.text = text;
        return;
    }

    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, text);

    if comment.text.count {
        append(*builder, " ");
        append(*builder, comment.text);
    }

    comment.text = builder_to_string(*builder);
}

ge_is_prefix :: (comment: Notes.Note) -> bool {
    text := trim_left(comment.text);
    if begins_with(text, "///<") || begins_with(text, "//!<") return false;
    return comment.location.line != 0 || contains(comment.text, "\n");
}

ge_indentation :: (builder: *String_Builder) {
    generator := gp_current_generator();
    assert(generator != null, "Bindings_Generator: indentation requires an active generator");
    assert(generator.tab_depth >= 0, "Bindings_Generator: negative indentation depth");
    for 0..generator.tab_depth - 1 append(builder, TAB_STRING);
}

// Strip only the marker's padding; indentation after it belongs to Markdown/code.
ge_comment_body :: (line: string) -> string {
    line := trim_right(line, " \t\r");
    start := trim_left(line, " \t");

    if start == "*/" return "";

    if begins_with(start, "/*") {
        line = slice(start, 2, start.count - 2);
        if begins_with(line, "*") || begins_with(line, "!") {
            line = slice(line, 1, line.count - 1);
            // `/**<` and `/*!<` document the member before them.
            if begins_with(line, "<") line = slice(line, 1, line.count - 1);
        }
    } else if begins_with(start, "//") {
        line = slice(start, 2, start.count - 2);
        if begins_with(line, "/") || begins_with(line, "!") line = slice(line, 1, line.count - 1);
        if begins_with(line, "<") line = slice(line, 1, line.count - 1);
    } else if begins_with(start, "*") {
        line = slice(start, 1, start.count - 1);
    }

    if ends_with(line, "*/") line = slice(line, 0, line.count - 2);
    if begins_with(line, " ") line = slice(line, 1, line.count - 1);

    return trim_right(line, " \t\r");
}

// Whether `word` is made of rule characters only (`-`, `=`, `_`, `~`, `#`, `+`, `/` and `*`) and is at least three long.
//
// Three is the shortest run that is a rule: `--` is a dash, `==` a comparison, `**` bold or a pointer to a pointer
// and `//` a path, while `---` is already a Markdown rule.
ge_is_fence_word :: (word: string) -> bool {
    if word.count < 3 return false;

    for c: word if c != #char "-" && c != #char "=" && c != #char "_" && c != #char "~" && c != #char "#" && c != #char "+" && c != #char "/" && c != #char "*" return false;

    return true;
}

// Whether `byte` separates the words of a line of a comment.
ge_is_comment_space :: (byte: u8) -> bool {
    return byte == #char " " || byte == #char "\t";
}

// The part of `text`, a trimmed line of a comment, that is left once the fence a header draws around its section
// titles is cut off: the bounds `low` and `high` of the title, which are `0` and `text.count` when there is no fence.
//
// A fence is a run of rule characters (see [ge_is_fence_word]) that stands alone as the first or the last word of the
// line. A line that is only a fence, or the `*` and `**` left of `/***` and `***/` once their markers are cut, has
// nothing left. A run inside the text, or part of a word (`AddFont***`, `---->`), belongs to the text.
ge_fence_bounds :: (text: string) -> low: int, high: int {
    if !text.count return 0, 0;

    stars := true;
    for c: text if c != #char "*" stars = false;

    if stars || ge_is_fence_word(text) return text.count, text.count;

    low := 0;
    high := text.count;

    word_end := 0;

    while word_end < text.count && !ge_is_comment_space(text[word_end]) word_end += 1;

    word_start := text.count;
    while word_start > 0 && !ge_is_comment_space(text[word_start - 1]) word_start -= 1;

    // A line of one word has no title between fences.
    if word_end < text.count {
        if ge_is_fence_word(slice(text, 0, word_end)) {
            low = word_end;
            while low < text.count && ge_is_comment_space(text[low]) low += 1;
        }

        if word_start >= low && ge_is_fence_word(slice(text, word_start, text.count - word_start)) {
            high = word_start;
            while high > low && ge_is_comment_space(text[high - 1]) high -= 1;
        }
    }

    return low, high;
}

// `text`, a trimmed line of a comment, without its fence (see [ge_fence_bounds]), and with every stretch of spaces and
// tabs between its words a single space.
//
// ```
// ge_strip_comment_fences("-**** Title ****")           // "Title"
// ge_strip_comment_fences("*******\tCreation\t*******")   // "Creation"
// ge_strip_comment_fences("a ---- b")                   // "a ---- b"
// ```
ge_strip_comment_fences :: (text: string) -> string {
    low, high := ge_fence_bounds(text);
    result := slice(text, low, max(high - low, 0));

    if !contains(result, "\t") return result;

    return replace(result, "\t", " ");
}

// Whether `text`, a trimmed line of a comment, ends with the `*` of the right edge of a box: a star after a space.
ge_has_box_edge :: (text: string) -> bool {
    return text.count >= 2 && text[text.count - 1] == #char "*" && (text[text.count - 2] == #char " " || text[text.count - 2] == #char "\t");
}

// Whether the lines of a comment are a box a header draws around its text: fence lines, and every other line ends with
// the star of the box's right edge, as `/****` `*     Title     *` `****/` does.
ge_is_comment_box :: (bodies: [] string) -> bool {
    fences, edges := 0;

    for body: bodies {
        text := trim(body);

        if !text.count continue;

        if !ge_strip_comment_fences(text).count {
            fences += 1;
            continue;
        }

        if !ge_has_box_edge(text) return false;

        edges += 1;
    }

    return fences > 0 && edges > 0;
}

// `body`, a line of a box, as the text it holds: without the right edge, and centered titles without their indentation.
ge_comment_box_text :: (body: string) -> string {
    text := trim(body);

    // A row of the box with nothing in it.
    if text == "*" return "";

    if ge_has_box_edge(text) text = trim_right(slice(text, 0, text.count - 1));

    return text;
}

// Replaces each line of `bodies`, in place, by the text it holds when they are a box (see `ge_is_comment_box`).
ge_open_comment_box :: (bodies: [] string) {
    if !ge_is_comment_box(bodies) return;

    for *bodies it.* = ge_comment_box_text(it.*);
}

// Paragraphs wrap at words; list continuations stay inside their Markdown item.
ge_comment_paragraph :: (builder: *String_Builder, paragraph: *String_Builder, width: int) {
    text := builder_to_string(paragraph);

    defer free(text);
    if !text.count return;

    // A list inside a list starts with the spaces that nest it.
    lead := 0;
    while lead < text.count && text[lead] == #char " " lead += 1;

    hanging := tprint("%%", slice("          ", 0, min(lead, 10)), ge_hanging(slice(text, lead, text.count - lead)));
    words := split(text, " ");

    defer array_free(words);
    column := lead;

    for 1..lead append(builder, " ");

    for word: words {
        if !word.count continue;

        if column > lead && column + 1 + word.count > width {
            append(builder, "\n");
            append(builder, hanging);
            column = hanging.count;
        } else if column > lead {
            append(builder, " ");
            column += 1;
        }

        append(builder, word);
        column += word.count;
    }

    append(builder, "\n");
}

// Separate the next block with one empty line, unless it opens the doc or follows one.
ge_comment_break :: (output: *String_Builder) {
    length := builder_string_length(output);
    if !length return;

    text := builder_to_string(output, do_reset = false);

    defer free(text);
    if !ends_with(text, "\n\n") append(output, "\n");
}

// Whether the next line with text at or after `from` is indented four spaces or a tab.
ge_indented_follows :: (bodies: [] string, from: int) -> bool {
    if from >= bodies.count return false;

    for from..bodies.count - 1 {
        if !trim(bodies[it]).count continue;
        return begins_with(bodies[it], "    ") || begins_with(bodies[it], "\t");
    }

    return false;
}

ge_comments_enabled :: () -> bool {
    options := gp_current_options();
    return !options || options.try_to_preserve_comments;
}

// Resolve the formatter settings once per generator, from the caller's directory.
ge_comment_width :: () -> int {
    generator := gp_current_generator();
    defaults: GE_Format.Format_Config;

    if !generator return defaults.max_width;
    if generator.comment_max_width return generator.comment_max_width;

    pool: GE_Pool.Pool;

    GE_Pool.set_allocators(*pool, context.allocator);
    defer GE_Pool.release(*pool);
    push_context,defer_pop;
    push_allocator(GE_Pool.pool_allocator_proc, *pool);
    directory := GE_Basic.get_working_directory();
    if !directory.count return 0;

    reader :: (path: string) -> string, bool {
        return GE_File.read_entire_file(path);
    }

    config, _, failure_ok := GE_Format.find_config(directory, reader);
    ok := failure_ok.kind == .NONE;
    error := GE_Format.error_text(failure_ok);

    if !ok {
        GE_Basic.log_error("Bindings_Generator: formatter config: %\n", error);
        return 0;
    }

    generator.comment_max_width = config.max_width;

    return config.max_width;
}

// Names the declaration whose comment is written next, so the comment does not link to it; an empty name ends that.
ge_set_comment_subject :: (name: string, enumeration: *Enum = null) {
    generator := gp_current_generator();
    if !generator return;

    generator.comment_subject = name;
    generator.comment_enum = enumeration;
}

// The lines of `comment` that start with a tag whose text follows the parameters: `\return`, `\retval`, `\throws`, `\sa`.
ge_is_closing_tag :: (line: string) -> bool {
    text := trim(ge_comment_body(line));
    if text.count < 2 || (text[0] != #char "\\" && text[0] != #char "@") return false;

    word, _ := ge_split_word(slice(text, 1, text.count - 1));
    word = to_lower_copy(word);

    return word == "return" || word == "returns" || word == "result" || word == "retval" || word == "throw" || word == "throws" || word == "exception" || word == "sa" || word == "see";
}

// `comment`, the comment above a function, with a `\param` line for each parameter that has a comment of its own
// (`int v /**< [in] the value */`). The lines go before the first `\return` or the like, or at the end.
ge_with_parameter_comments :: (comment: Notes.Note, function: *Function) -> Notes.Note {
    if !function || !function.type || !function.type.type_of_function return comment;

    lines: [..] string;
    lines.allocator = temp;

    for argument: function.type.type_of_function.arguments {
        if !argument || !argument.comment.text.count continue;

        words: String_Builder;
        words.allocator = temp;

        for line: split(argument.comment.text, "\n") {
            body := trim(ge_comment_body(line));
            if !body.count continue;

            if builder_string_length(*words) append(*words, " ");
            append(*words, body);
        }

        described := builder_to_string(*words);
        if !described.count continue;

        direction := "";

        if begins_with(described, "[") {
            close := find_index_from_left(described, #char "]");

            if close > 0 {
                direction = slice(described, 0, close + 1);
                described = trim_left(slice(described, close + 1, described.count - close - 1));
            }
        }

        name := ifx argument.output_name.count then argument.output_name else argument.name;

        array_add(*lines, tprint("\\param% % %", direction, name, described));
    }

    if !lines.count return comment;

    existing := split(comment.text, "\n");
    insert := existing.count;

    for line, index: existing {
        if ge_is_closing_tag(line) {
            insert = index;
            break;
        }
    }

    // The end of a `/** ... */` block is its last line: the lines go in front of it.
    if insert == existing.count && existing.count && trim(existing[existing.count - 1]) == "*/" insert -= 1;

    result: String_Builder;
    result.allocator = temp;

    for 0..insert - 1 {
        append(*result, existing[it]);
        append(*result, "\n");
    }

    for lines {
        append(*result, "// ");
        append(*result, it);
        append(*result, "\n");
    }

    for insert..existing.count - 1 {
        append(*result, existing[it]);
        if it + 1 < existing.count append(*result, "\n");
    }

    merged := comment;
    merged.text = builder_to_string(*result);
    if merged.location.line == 0 merged.location.line = 1;

    return merged;
}

ge_prefix_comment :: (builder: *String_Builder, comment: Notes.Note, indent: bool) {
    if !ge_comments_enabled() || !ge_is_prefix(comment) || !comment.text.count return;

    width := ge_comment_width();
    if !width {
        builder.failed = true;
        return;
    }

    generator := gp_current_generator();
    depth := ifx generator then generator.tab_depth else 0;
    text := ge_comment_text(comment.text, max(1, width - depth * TAB_STRING.count - 3));

    defer free(text);
    // A comment that only fenced off a section has no text left.
    if !text.count return;

    lines := split(text, "\n");

    defer array_free(lines);

    for line: lines {
        append(builder, "//");

        if line.count {
            append(builder, " ");
            append(builder, line);
        }

        append(builder, "\n");
        if indent ge_indentation(builder);
    }
}

ge_postfix_comment :: (builder: *String_Builder, comment: Notes.Note) {
    if !ge_comments_enabled() || !comment.text.count || ge_is_prefix(comment) return;

    width := ge_comment_width();
    if !width {
        builder.failed = true;
        return;
    }

    // The doc reader takes a field's trailing doc from this line only. Moving a
    // continuation below it would document the next field instead.
    text := ge_comment_text(comment.text, width - 3, blocks = false);

    defer free(text);
    if !text.count return;

    append(builder, " // ");
    for byte: text append(builder, ifx byte == #char "\n" then #char " " else byte);
}

ge_name_width :: (decl: *Declaration, ignore_flags: bool) -> int {
    assert(decl != null, "Bindings_Generator: null declaration in alignment input");
    if decl.kind != .DECLARATION && decl.kind != .TYPEDEF && decl.kind != .MACRO_DEFINITION && decl.kind != .BITFIELD return 0;
    // These eligible non-function categories move only for extern classification.
    // Functions are excluded above regardless of the move-functions option.
    if decl.storage_class == .Extern return 0;

    width := decl.output_name.count;

    if !ignore_flags {
        if (decl.decl_flags & .QUALIFIER_AS) != 0 width += "#as ".count;

        if (decl.decl_flags & .QUALIFIER_USING) != 0 {
            width += "using ".count;
            if decl.using_except.count width += ",except()".count + decl.using_except.count;
        }
    }

    return width;
}

ge_owned_clang_string :: (native: CXString) -> string {
    defer clang_disposeString(native);
    pointer := clang_getCString(native);
    if !pointer return "";
    return copy_string(to_string(pointer));
}

ge_cursor_name :: (cur: CXCursor) -> string {
    name := ge_owned_clang_string(clang_getCursorSpelling(cur));
    if contains(name, " at ") {
        free(name);
        return "";
    }

    return name;
}

ge_spacing :: (builder: *String_Builder, last: *Location, location: Location, flags: Declaration_Flags, mimic: bool) {
    assert(last != null, "Bindings_Generator: null previous spacing location");
    previous := last.*;

    last.* = location;
    if (flags & .NO_SPACING) == 0 append(builder, "\n");

    // Subtraction only after ordering prevents unsigned wrap at u32's boundary.
    separated := location.line != previous.line && (location.line < previous.line || location.line - previous.line != 1);
    if mimic && previous.file && (previous.file != location.file || separated) append(builder, "\n");
}

ge_fill_comment :: (comment: *Notes.Note, cur: CXCursor, location: Location) {
    assert(comment != null, "Bindings_Generator: null comment destination");
    native := clang_Cursor_getRawCommentText(cur);

    defer clang_disposeString(native);
    pointer := clang_getCString(native);
    if !pointer return;

    text := trim(to_string(pointer));
    if !text.count return;

    comment.text = copy_string(text);
    start := clang_getRangeStart(clang_Cursor_getCommentRange(cur));
    beginning: Location;

    clang_getExpansionLocation(start, *beginning.file, *beginning.line, *beginning.column, null);
    if beginning.line < location.line comment.location = beginning;
}

GE_Debug_Walk :: struct {
    saved_context: #Context;
    depth: int;
}

ge_debug_cursor :: (cur: CXCursor) {
    walk: GE_Debug_Walk;
    walk.saved_context = context;
    clang_visitChildren(cur, ge_debug_child, *walk);
}

ge_debug_child :: (cur: CXCursor, _parent: CXCursor, data: *void) -> CXChildVisitResult #c_call {
    walk := cast(*GE_Debug_Walk) data;

    push_context {
        context = walk.saved_context;
        kind := ge_owned_clang_string(clang_getCursorKindSpelling(cur.kind));

        defer free(kind);
        name := ge_owned_clang_string(clang_getCursorSpelling(cur));

        defer free(name);
        builder: String_Builder;

        defer free_buffers(*builder);
        for 0..walk.depth - 1 append(*builder, TAB_STRING);

        append(*builder, kind);
        append(*builder, " ");
        append(*builder, name);
        append(*builder, "\n");
        message := builder_to_string(*builder);

        defer free(message);
        GE_Basic.log("%", message);
        walk.depth += 1;
        defer walk.depth -= 1;
        clang_visitChildren(cur, ge_debug_child, walk);
    }

    return .Continue;
}
