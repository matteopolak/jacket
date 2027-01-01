// The escapes of a string literal, decoded in one place: `#load`ed into `Jai_Lexer` and into
// `Extensions/Reflect`, whose notes quote strings as the language does.

#scope_module

// Decodes the escape whose backslash is just before `text[at.*]` into `out`, and leaves `at.*` past
// what it read. Returns what is wrong with it, or "" when nothing is.
read_escape :: (text: string, at: *s64, out: *String_Builder) -> problem: string {
    if at.* >= text.count return "unterminated string literal";

    c := text[at.*];

    at.* += 1;

    if c == {
        case #char "n"; append(out, cast(u8) 10);
        case #char "r"; append(out, cast(u8) 13);
        case #char "t"; append(out, cast(u8) 9);
        case #char "0"; append(out, cast(u8) 0);
        case #char "e"; append(out, cast(u8) 0x1b);
        case #char "a"; append(out, cast(u8) 0x07);
        case #char "b"; append(out, cast(u8) 0x08);
        case #char "f"; append(out, cast(u8) 0x0c);
        case #char "v"; append(out, cast(u8) 0x0b);
        case #char "%"; append(out, cast(u8) 0x1f);
        case #char "\\"; append(out, c);
        case #char "\""; append(out, c);
        case #char "'"; append(out, c);
        case 10; // A backslash at the end of a line joins it to the next.
        case #char "x";
            value, ok := read_hex_digits(text, at, 2);

            if !ok return "\\x escape requires two hexadecimal digits";

            append(out, cast(u8) value);
        case #char "u";
            value, ok := read_hex_digits(text, at, 4);

            if !ok return "\\u escape requires four hexadecimal digits";

            return append_scalar(out, value);
        case #char "U";
            value, ok := read_hex_digits(text, at, 8);

            if !ok return "\\U escape requires eight hexadecimal digits";

            return append_scalar(out, value);
        case #char "d";
            value := 0;

            for 0..2 {
                if at.* >= text.count || text[at.*] < #char "0" || text[at.*] > #char "9" return "\\d escape requires three decimal digits";

                value = value * 10 + text[at.*] - #char "0";
                at.* += 1;
            }

            if value > 255 return "decimal escape exceeds one byte";

            append(out, cast(u8) value);
        case;
            append(out, c);

            return "unknown string escape";
    }

    return "";
}

#scope_file

read_hex_digits :: (text: string, at: *s64, digits: int) -> u32, bool {
    value: u32;

    for 1..digits {
        if at.* >= text.count return 0, false;

        c := text[at.*];
        digit: u32;

        if c >= #char "0" && c <= #char "9" digit = c - #char "0";
        else if c >= #char "A" && c <= #char "F" digit = c - #char "A" + 10;
        else if c >= #char "a" && c <= #char "f" digit = c - #char "a" + 10;
        else return 0, false;

        value = (value << 4) | digit;
        at.* += 1;
    }

    return value, true;
}

// The code point as UTF-8.
append_scalar :: (out: *String_Builder, value: u32) -> problem: string {
    if value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff) return "invalid Unicode scalar in string escape";

    if value < 0x80 {
        append(out, cast(u8) value);
    } else if value < 0x800 {
        append(out, cast(u8) (0xc0 | (value >> 6)));
        append(out, cast(u8) (0x80 | (value & 0x3f)));
    } else if value < 0x10000 {
        append(out, cast(u8) (0xe0 | (value >> 12)));
        append(out, cast(u8) (0x80 | ((value >> 6) & 0x3f)));
        append(out, cast(u8) (0x80 | (value & 0x3f)));
    } else {
        append(out, cast(u8) (0xf0 | (value >> 18)));
        append(out, cast(u8) (0x80 | ((value >> 12) & 0x3f)));
        append(out, cast(u8) (0x80 | ((value >> 6) & 0x3f)));
        append(out, cast(u8) (0x80 | (value & 0x3f)));
    }

    return "";
}

Basic :: #import "Basic";

append :: Basic.append;
String_Builder :: Basic.String_Builder;
