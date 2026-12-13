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
        if begins_with(line, "*") || begins_with(line, "!") line = slice(line, 1, line.count - 1);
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

// Whether `word` is made of fence characters only (`-`, `=`, `_`, `~`, `#`, `+` and `*`) and is at least three long.
ge_is_fence_word :: (word: string) -> bool {
    if word.count < 3 return false;

    for c: word if c != #char "-" && c != #char "=" && c != #char "_" && c != #char "~" && c != #char "#" && c != #char "+" && c != #char "*" return false;

    return true;
}

// `text`, a trimmed line of a comment, without the fence a header draws around its section titles: `/*-**** Title ****/`
// leaves `Title`. A line that is only a fence, or the `*` and `**` left of `/***` and `***/` once their markers are cut,
// is empty.
ge_strip_comment_fences :: (text: string) -> string {
    if !text.count return text;

    stars := true;
    for c: text if c != #char "*" stars = false;

    if stars || ge_is_fence_word(text) return "";

    result := text;
    space := find_index_from_left(result, #char " ");

    if space > 0 && ge_is_fence_word(slice(result, 0, space)) result = trim_left(slice(result, space, result.count - space));

    space = find_index_from_right(result, #char " ");
    if space > 0 && ge_is_fence_word(slice(result, space + 1, result.count - space - 1)) result = trim_right(slice(result, 0, space));

    return result;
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

    hanging := ifx begins_with(text, "- ") then "  " else "";
    words := split(text, " ");

    defer array_free(words);
    column := 0;

    for word: words {
        if !word.count continue;

        if column && column + 1 + word.count > width {
            append(builder, "\n");
            append(builder, hanging);
            column = hanging.count;
        } else if column {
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

// The text of a C comment as Markdown wrapped at `width`. With `blocks` off the comment is one line written after
// a declaration, so indentation inside it is spacing, not a code block.
ge_comment_text :: (raw: string, width: int, blocks := true) -> string {
    normalized: String_Builder;

    defer free_buffers(*normalized);
    unix := replace(raw, "\r\n", "\n");

    defer free(unix);
    canonical := replace(unix, "\r", "\n");

    defer free(canonical);
    lines := split(canonical, "\n");

    defer array_free(lines);

    for line: lines {
        append(*normalized, ge_comment_body(line));
        append(*normalized, "\n");
    }

    clean := builder_to_string(*normalized);

    defer free(clean);
    bodies := split(trim(clean, "\r\n"), "\n");

    defer array_free(bodies);

    ge_open_comment_box(bodies);

    output, paragraph: String_Builder;

    defer free_buffers(*output);
    defer free_buffers(*paragraph);
    code := false;
    fenced := false;
    listing := false;

    for body: bodies {
        text := trim(body);

        // The decoration of a header's section titles carries no text, and would be joined to the line next to it.
        if !code && !fenced && !(blocks && (begins_with(body, "    ") || begins_with(body, "\t"))) {
            plain := ge_strip_comment_fences(text);

            if !plain.count && text.count {
                ge_comment_paragraph(*output, *paragraph, width);
                continue;
            }

            text = plain;
        }

        tagged := begins_with(text, "@") || begins_with(text, "\\");
        tag, rest: string;

        if tagged {
            end := 1;
            while end < text.count && text[end] != #char " " && text[end] != #char "\t" && text[end] != #char "[" end += 1;
            tag = slice(text, 1, end - 1);
            rest = trim_left(slice(text, end, text.count - end));
        }

        indented := blocks && !tagged && !code && text.count > 0 && (begins_with(body, "    ") || begins_with(body, "\t"));

        // A block indented four spaces after an empty line is code to Markdown; it gets a fence so the doc says so.
        if fenced && !indented && !(!text.count && ge_indented_follows(bodies, it_index + 1)) {
            append(*output, "```\n");
            fenced = false;
        }

        if code {
            if tag == "endcode" || begins_with(text, "```") {
                append(*output, "```\n");
                code = false;
            } else {
                append(*output, body);
                append(*output, "\n");
            }

            continue;
        }

        structural := tagged || !text.count || begins_with(text, "```") || begins_with(text, "- ") || indented;
        if structural ge_comment_paragraph(*output, *paragraph, width);
        // Each tag is its own Markdown block; consecutive params stay one list.
        if tagged && !(tag == "param" && listing) ge_comment_break(*output);
        if structural listing = tag == "param";

        if !text.count {
            append(*output, "\n");
            continue;
        }

        if tag == "code" || begins_with(text, "```") {
            append(*output, ifx tagged then "```c\n" else tprint("%\n", body));
            code = true;
            continue;
        }

        if indented {
            if !fenced && (it_index == 0 || !trim(bodies[it_index - 1]).count) {
                append(*output, "```\n");
                fenced = true;
            }

            append(*output, body);
            append(*output, "\n");
            continue;
        }

        if tagged {
            if tag == "brief" text = rest;
            else if tag == "param" {
                if begins_with(rest, "[") {
                    end := 0;
                    while end < rest.count && rest[end] != #char "]" end += 1;
                    if end < rest.count rest = trim_left(slice(rest, end + 1, rest.count - end - 1));
                }

                end := 0;
                while end < rest.count && rest[end] != #char " " && rest[end] != #char "\t" end += 1;

                text = tprint("- %: %", slice(rest, 0, end), trim_left(slice(rest, end, rest.count - end)));
            } else if tag == "return" || tag == "returns" text = tprint("Returns %", rest);
            else if tag == "see" || tag == "sa" text = tprint("See also: %", rest);
            else if tag == "note" || tag == "warning" || tag == "deprecated" {
                label := ifx tag == "note" then "Note" else ifx tag == "warning" then "Warning" else "Deprecated";
                text = tprint("**%** %", label, rest);
            } else text = slice(text, 1, text.count - 1);
        }

        if builder_string_length(*paragraph) append(*paragraph, " ");

        append(*paragraph, text);
    }

    if fenced append(*output, "```\n");

    ge_comment_paragraph(*output, *paragraph, width);
    result := builder_to_string(*output);
    // Ignore delimiter-only edge lines, not meaningful empty lines within the doc.
    trimmed := copy_string(trim(result, "\n\r"));

    free(result);

    return trimmed;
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
