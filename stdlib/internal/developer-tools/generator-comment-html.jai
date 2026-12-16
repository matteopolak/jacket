#scope_module

// The HTML and Javadoc of a header comment, written as Markdown: lists, `<pre>` blocks, links, `{@link x}` and the
// character entities. Android's headers use all of them.

// The state of `ge_html_blocks` while it copies a comment.
Html_Blocks :: struct {
    output: String_Builder;
    last: u8 = #char "\n"; // The last byte written, to start a block on a line of its own.
    depth: int; // How many lists are open.
    ordered: [..] bool; // For each open list, whether its items are numbered.
    in_pre: bool;
    fresh: bool; // Just inside `<pre>`: the line break after the tag is not part of the code.
}

// Writes `text` to `state`.
ghb_write :: (state: *Html_Blocks, text: string) {
    if !text.count return;

    append(*state.output, text);
    state.last = text[text.count - 1];
}

// Writes the byte `byte` to `state`.
ghb_byte :: (state: *Html_Blocks, byte: u8) {
    append(*state.output, byte);
    state.last = byte;
}

// Ends the line being written, if there is one.
ghb_line :: (state: *Html_Blocks) {
    if state.last != #char "\n" ghb_write(state, "\n");
}

// The character `entity` (`lt` for `&lt;`) stands for, or zero.
ge_entity_byte :: (entity: string) -> u8 {
    if entity == "lt" return #char "<";
    if entity == "gt" return #char ">";
    if entity == "amp" return #char "&";
    if entity == "quot" return #char "\"";
    if entity == "apos" return #char "'";
    if entity == "nbsp" return #char " ";

    return 0;
}

// The entity at `text[at]` (`&lt;`): the byte it stands for, and the index after it; `at` itself when it is none.
ge_entity :: (text: string, at: int) -> u8, int {
    if text[at] != #char "&" return 0, at;

    close := at + 1;
    while close < text.count && close - at < 7 && is_alpha(text[close]) close += 1;

    if close >= text.count || text[close] != #char ";" || close == at + 1 return 0, at;

    byte := ge_entity_byte(slice(text, at + 1, close - at - 1));
    if !byte return 0, at;

    return byte, close + 1;
}

// The tag at `text[at]` as its lowercase name and whether it closes, and the index after its `>`; no name when it is
// not a tag of letters.
ge_tag_name :: (text: string, at: int) -> string, bool, int {
    start := at + 1;
    closing := start < text.count && text[start] == #char "/";

    if closing start += 1;

    end := start;
    while end < text.count && is_alpha(text[end]) end += 1;

    if end == start || end >= text.count return "", false, at;
    if text[end] != #char ">" && text[end] != #char " " && text[end] != #char "\n" && text[end] != #char "\t" && text[end] != #char "/" return "", false, at;

    close := find_index_from_left(text, #char ">", end);
    if close < 0 || close - at > 300 return "", false, at;

    return to_lower_copy(slice(text, start, end - start)), closing, close + 1;
}

// The rows of the HTML table in `region` (what is between `<table>` and `</table>`), one line each, with the text of
// each cell between ` | `. Tags inside a cell and the spacing of the source are dropped.
ge_table_rows :: (region: string) -> string {
    output: String_Builder;
    cells: [..] string;
    cell: String_Builder;
    i := 0;

    while i < region.count {
        byte := region[i];
        name: string;
        closing := false;
        after := i;

        if byte == #char "<" name, closing, after = ge_tag_name(region, i);

        if name.count {
            if (name == "td" || name == "th") && closing array_add(*cells, trim(builder_to_string(*cell)));

            if name == "tr" && closing && cells.count {
                append(*output, trim_right(join(..cells, separator = " | ")));
                append(*output, "\n");
                array_reset(*cells);
            }

            i = after;
            continue;
        }

        decoded, entity_after := ge_entity(region, i);

        if entity_after != i {
            append(*cell, decoded);
            i = entity_after;
            continue;
        }

        // The spacing of the source is one space.
        if byte == #char "\n" || byte == #char "\t" || byte == #char " " {
            if builder_string_length(*cell) append(*cell, " ");
        } else append(*cell, byte);

        i += 1;
    }

    return builder_to_string(*output);
}

// Handles the tag `name` of a list or a block of code at the start of `text[at]`. Returns the index after it, or `at`
// when the tag is none of them.
ghb_tag :: (state: *Html_Blocks, text: string, at: int) -> int {
    name, closing, after := ge_tag_name(text, at);
    if !name.count return at;

    if state.in_pre {
        if name == "code" return after;

        if name == "pre" && closing {
            ghb_line(state);
            ghb_write(state, "```\n");
            state.in_pre = false;

            return after;
        }

        return at;
    }

    if name == "pre" && !closing {
        ghb_line(state);
        ghb_write(state, "\n```\n");
        state.in_pre = true;
        state.fresh = true;

        return after;
    }

    if name == "ul" || name == "ol" {
        if closing {
            if state.depth > 0 {
                state.depth -= 1;
                array_resize(*state.ordered, state.depth);
            }

            ghb_line(state);
            if state.depth == 0 ghb_write(state, "\n");
        } else {
            state.depth += 1;
            array_add(*state.ordered, name == "ol");
            ghb_line(state);
        }

        return after;
    }

    if name == "li" {
        if closing return after;

        ghb_line(state);
        if state.depth > 1 ghb_write(state, "  ");

        ghb_write(state, ifx state.depth > 0 && state.ordered[state.depth - 1] then "1. " else "- ");

        return after;
    }

    if name == "table" && !closing {
        close := find_index_from_left(text, "</table>", after);
        if close < 0 return at;

        ghb_line(state);
        ghb_write(state, "\n```text\n");
        ghb_write(state, ge_table_rows(slice(text, after, close - after)));
        ghb_write(state, "```\n");

        return close + "</table>".count;
    }

    if name == "p" {
        ghb_line(state);
        ghb_write(state, "\n");

        return after;
    }

    return at;
}

// `text`, a comment, with its HTML lists and `<pre>` blocks turned into lines of Markdown. A nested list is indented
// two spaces and deeper lists are written at that depth. Everything else is left for `ge_inline_markup`.
ge_html_blocks :: (text: string) -> string {
    if !contains(text, "<") return text;

    state: Html_Blocks;
    i := 0;

    while i < text.count {
        byte := text[i];

        if byte == #char "<" {
            after := ghb_tag(*state, text, i);

            if after != i {
                i = after;
                continue;
            }
        }

        if state.fresh && byte == #char "\n" {
            state.fresh = false;
            i += 1;
            continue;
        }

        state.fresh = false;

        // The spaces between the tags of a list are not text.
        if byte == #char " " && state.last == #char "\n" && state.depth > 0 && !state.in_pre {
            i += 1;
            continue;
        }

        if state.in_pre && byte == #char "&" {
            decoded, after := ge_entity(text, i);

            if after != i {
                ghb_byte(*state, decoded);
                i = after;
                continue;
            }
        }

        ghb_byte(*state, byte);
        i += 1;
    }

    if state.in_pre ghb_write(*state, "\n```\n");

    return builder_to_string(*state.output);
}

// Joins the lines of `bodies` that hold a `{@link ...}` or `<a href=...>` that is not closed with the lines after it,
// so one line holds the whole of it.
ge_join_open_tags :: (bodies: [] string) -> [] string {
    joined: [..] string;
    index := 0;

    while index < bodies.count {
        line := bodies[index];

        index += 1;

        for 1..5 {
            if !(ge_has_open_tag(line) || ge_has_open_link_label(line)) || index >= bodies.count || !trim(bodies[index]).count break;

            line = tprint("% %", line, trim(bodies[index]));
            index += 1;
        }

        array_add(*joined, line);
    }

    return joined;
}

// Whether `line` ends inside the text of a `[text](target)` link: a `[` after a space with no `]` after it, which is
// followed by `](` in one of the lines after it (checked by the joined line growing one).
ge_has_open_link_label :: (line: string) -> bool {
    bracket := find_index_from_right(line, #char "[");

    if bracket < 0 || find_index_from_left(line, #char "]", bracket) >= 0 return false;
    if bracket > 0 && line[bracket - 1] != #char " " && line[bracket - 1] != #char "(" return false;

    return bracket + 1 < line.count && line[bracket + 1] != #char "[";
}

// Whether `line` holds a `{@name` with no `}` after it, or an `<a ` with no `</a>` after it.
ge_has_open_tag :: (line: string) -> bool {
    brace := find_index_from_right(line, "{@");

    if brace >= 0 && find_index_from_left(line, #char "}", brace) < 0 return true;

    anchor := find_index_from_right(line, "<a ");

    return anchor >= 0 && find_index_from_left(line, "</a>", anchor) < 0;
}

// `{@link target label}`, `{@code text}` and the like at `text[at]`, written to `builder`: a link or code. Returns
// the index after the `}`, or `at` when `text[at]` is none of them.
ge_inline_javadoc :: (builder: *String_Builder, text: string, at: int) -> int {
    if at + 2 >= text.count || text[at] != #char "{" || text[at + 1] != #char "@" return at;

    close := find_index_from_left(text, #char "}", at);
    if close < 0 return at;

    inner := slice(text, at + 2, close - at - 2);
    name, rest := ge_split_word(inner);
    rest = trim(rest);

    if name == "code" || name == "literal" {
        print_to_builder(builder, "`%`", rest);

        return close + 1;
    }

    if name != "link" && name != "linkplain" && name != "see" return at;

    target, _ := ge_split_word(rest);

    // `Class#member` is a Java name; `#NAME` is a name of the header.
    bare := ifx begins_with(target, "#") then slice(target, 1, target.count - 1) else target;
    bare = ifx ends_with(bare, "()") then slice(bare, 0, bare.count - 2) else bare;

    if !bare.count return at;

    print_to_builder(builder, "%", ge_reference(bare, bare));

    return close + 1;
}

// `<a href="url">text</a>` at `text[at]`, written to `builder` as a Markdown link when the address is absolute and as
// the text otherwise. Returns the index after `</a>`, or `at` when `text[at]` is none.
ge_inline_anchor :: (builder: *String_Builder, text: string, at: int) -> int {
    if !begins_with(slice(text, at, text.count - at), "<a ") return at;

    open := find_index_from_left(text, #char ">", at);
    close := find_index_from_left(text, "</a>", at);

    if open < 0 || close < 0 || close < open return at;

    quote := find_index_from_left(text, "href=\"", at);
    address: string;

    if quote >= 0 && quote < open {
        start := quote + 6;
        end := find_index_from_left(text, #char "\"", start);
        if end > start && end < open address = slice(text, start, end - start);
    }

    label := trim(slice(text, open + 1, close - open - 1));

    if address.count && (begins_with(address, "http://") || begins_with(address, "https://")) print_to_builder(builder, "[%](%)", label, address);
    else append(builder, label);

    return close + 4;
}
