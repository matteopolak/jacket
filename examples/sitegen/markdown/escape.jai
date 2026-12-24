// HTML escaping, and the id a heading gets.

// Appends `text` with the characters HTML treats as markup written as entities.
append_escaped :: (out: *String_Builder, text: string) {
    for c: text {
        if c == {
            case #char "<"; append(out, "&lt;");
            case #char ">"; append(out, "&gt;");
            case #char "&"; append(out, "&amp;");
            case #char "\""; append(out, "&quot;");
            case; append(out, c);
        }
    }
}

// The words of HTML that `render_inline` wrote: tags are left out, an image gives its alternative
// text and entities are read back. The result is in temporary storage.
plain_text :: (html: string) -> string {
    out: String_Builder;
    i := 0;

    while i < html.count {
        rest := slice(html, i, html.count - i);

        if html[i] == #char "<" {
            // Attribute values are escaped, so the first `>` ends the tag.
            end := find_index_from_left(rest, #char ">");
            tag := slice(rest, 0, end + 1);

            if begins_with(tag, "<img ") {
                alt := slice(tag, find_index_from_left(tag, "alt=\"") + 5, tag.count);
                alt.count = find_index_from_left(alt, #char "\"");

                append(*out, plain_text(alt));
            }

            i += tag.count;
        } else if begins_with(rest, "&lt;") {
            append(*out, #char "<");
            i += 4;
        } else if begins_with(rest, "&gt;") {
            append(*out, #char ">");
            i += 4;
        } else if begins_with(rest, "&amp;") {
            append(*out, #char "&");
            i += 5;
        } else if begins_with(rest, "&quot;") {
            append(*out, #char "\"");
            i += 6;
        } else {
            append(*out, html[i]);
            i += 1;
        }
    }

    return builder_to_string(*out,, temp);
}

// `Hello, World!` becomes `hello-world`: letters and digits, ASCII ones in lower case, and one
// dash for each run of spaces and punctuation. Characters outside ASCII are kept, except the
// general punctuation block (dashes, curly quotes, ellipsis). The result is in temporary storage.
slugify :: (text: string) -> string {
    out: String_Builder;
    pending_dash := false;
    i := 0;

    while i < text.count {
        c := text[i];

        if c >= #char "A" && c <= #char "Z" c += 32;

        // U+2000 to U+207F are 0xE2 0x80 xx and 0xE2 0x81 xx in UTF-8.
        punctuation := c == 0xE2 && i + 2 < text.count && (text[i + 1] == 0x80 || text[i + 1] == 0x81);

        if punctuation {
            pending_dash = true;
            i += 3;
            continue;
        }

        if is_word_character(c) || c >= 0x80 {
            if pending_dash && builder_string_length(*out) > 0 append(*out, #char "-");

            pending_dash = false;
            append(*out, c);
        } else {
            pending_dash = true;
        }

        i += 1;
    }

    return builder_to_string(*out,, temp);
}

is_ascii_punctuation :: (c: u8) -> bool {
    return (c >= 33 && c <= 47) || (c >= 58 && c <= 64) || (c >= 91 && c <= 96) || (c >= 123 && c <= 126);
}

is_word_character :: (c: u8) -> bool {
    return (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || (c >= #char "0" && c <= #char "9");
}
