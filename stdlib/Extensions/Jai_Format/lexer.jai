// Trivia-preserving Jai tokenizer for the formatter.
//
// It mirrors the token boundaries of jaic's lexer (crates/jaic/src/lexer.rs): the same
// punctuation table (longest match first), `#string` here-strings, `@` notes, `\` identifier
// separators and `.5` float literals. Unlike the compiler it keeps comments as tokens and
// records the whitespace before every token, which is all the formatter needs.
//
// Why not Jai_Lexer: that module is the token contract a metaprogram reads (values, line and
// column pairs, no comments, no whitespace), and it does not keep what the formatter must
// reproduce byte for byte. So this is a second lexer by necessity; `PUNCTUATION` below is held to
// jaic's table by crates/jaic/tests/formatter_lexer.rs, which fails when the two drift apart.

#scope_module

Tok_Kind :: enum u8 {
    IDENT;
    NUMBER;
    STRING; // "..." (may span lines)
    HERE_STRING; // #string TAG ... TAG, from the `#` to the end of the closing tag
    DIRECTIVE; // #name
    NOTE; // @name, @name(args), @"text"
    PUNCT;
    LINE_COMMENT;
    BLOCK_COMMENT; // /* ... */, nested
    EOF;
}

Tok :: struct {
    kind: Tok_Kind;
    start: s64; // byte range in the source
    end: s64;
    body: s64; // for a here-string: where its body starts, after the header
    newlines: s32; // line breaks in the trivia before this token
    column: s32; // original column when the token starts a line (tabs count 4)
    ws_start: s64; // where the trivia before this token starts (end of the previous token)
}

Lex_Result :: struct {
    tokens: [..] Tok;
    error: string; // empty on success
    error_offset: s64;
}

// Longest first, exactly as in the compiler.
PUNCTUATION :: string.[
    "<<<=", ">>>=",
    "---", "&&=", "||=", "<<=", ">>=", "<<<", ">>>",
    "::", ":=", "->", "=>", "..", ".{", ".[", ".*", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "$$",
    "{", "}", "[", "]", "(", ")", ";", ",", ":", ".", "$", "`", "+", "-", "*", "/", "%", "=", "!",
    "<", ">", "|", "&", "^", "~", "?",
];

is_ident_start :: inline (c: u8) -> bool {
    return (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || c == #char "_" || c >= 0x80;
}

is_ident_char :: inline (c: u8) -> bool {
    return is_ident_start(c) || is_digit(c);
}

// U+00A0, the no-break space: a blank, though its bytes are otherwise read as a name's.
is_no_break_space :: inline (src: string, at: s64) -> bool {
    return at >= 0 && at + 1 < src.count && src[at] == 0xc2 && src[at + 1] == 0xa0;
}

name_continues :: inline (src: string, at: s64) -> bool {
    return is_ident_char(src[at]) && !is_no_break_space(src, at);
}

is_digit :: inline (c: u8) -> bool {
    return c >= #char "0" && c <= #char "9";
}

is_hex_digit :: inline (c: u8) -> bool {
    return is_digit(c) || (c >= #char "a" && c <= #char "f") || (c >= #char "A" && c <= #char "F");
}

lex :: (src: string) -> Lex_Result { // jailint: allow(cognitive_complexity)
    result: Lex_Result;

    array_reserve(*result.tokens, src.count / 4 + 16);

    at: s64 = 0;
    // A UTF-8 byte order mark is not a token; the formatter copies it through.
    if src.count >= 3 && src[0] == 0xEF && src[1] == 0xBB && src[2] == 0xBF at = 3;

    // A `#!` line right at the start (`#!/usr/bin/env jai`) is a line comment to the formatter;
    // the compiler skips it.
    shebang_at := at;

    fail :: (message: string, offset: s64) #expand {
        `result.error = message;
        `result.error_offset = offset;
        `return `result;
    }

    peek :: (n: s64) -> u8 #expand {
        if `at + n < `src.count return `src[`at + n];
        return 0;
    }

    while true {
        // Trivia: whitespace only. Comments are tokens.
        ws_start := at;
        newlines: s32 = 0;
        column: s32 = 0;

        while at < src.count {
            c := src[at];
            if c == #char "\n" {
                newlines += 1;
                column = 0;
                at += 1;
            } else if c == #char " " || c == #char "\r" || c == 0x0c || c == 0x0b {
                if c == #char " " column += 1;
                at += 1;
            } else if c == #char "\t" {
                column += 4;
                at += 1;
            } else if is_no_break_space(src, at) {
                column += 1;
                at += 2;
            } else {
                break;
            }
        }

        tok: Tok;
        tok.start = at;
        tok.newlines = newlines;
        tok.column = column;
        tok.ws_start = ws_start;

        if at >= src.count {
            tok.kind = .EOF;
            tok.end = at;
            array_add(*result.tokens, tok);
            return result;
        }

        c := src[at];
        if (c == #char "/" && peek(1) == #char "/") || (at == shebang_at && c == #char "#" && peek(1) == #char "!") {
            while at < src.count && src[at] != #char "\n" at += 1;

            // A carriage return belongs to the line break, not the comment.
            end := at;
            while end > tok.start && (src[end - 1] == #char "\r" || src[end - 1] == #char " " || src[end - 1] == #char "\t") end -= 1;

            tok.kind = .LINE_COMMENT;
            tok.end = end;
            at = end;
        } else if c == #char "/" && peek(1) == #char "*" {
            at += 2;
            depth := 1;
            while depth > 0 {
                if at >= src.count fail("unterminated block comment", tok.start);

                if src[at] == #char "/" && peek(1) == #char "*" {
                    depth += 1;
                    at += 2;
                } else if src[at] == #char "*" && peek(1) == #char "/" {
                    depth -= 1;
                    at += 2;
                } else {
                    at += 1;
                }
            }

            tok.kind = .BLOCK_COMMENT;
            tok.end = at;
        } else if is_ident_start(c) {
            lex_ident(src, *at);

            // `group\_fraction`: a backslash (optionally followed by blanks) joins identifier parts. One with no part after it
            // only pads the name, and belongs to it: `arrow.to\, x` next to `arrow.from, x`.
            while at < src.count && src[at] == #char "\\" {
                skip := 1;
                while at + skip < src.count && (src[at + skip] == #char " " || src[at + skip] == #char "\t") skip += 1;

                if at + skip >= src.count || !name_continues(src, at + skip) {
                    at += 1;
                    break;
                }

                at += skip;
                lex_ident(src, *at);
            }

            tok.kind = .IDENT;
            tok.end = at;
        } else if is_digit(c) || at_leading_dot_float(src, at) {
            lex_number(src, *at);
            tok.kind = .NUMBER;
            tok.end = at;
        } else if c == #char "\"" {
            at += 1;

            while true {
                if at >= src.count fail("unterminated string", tok.start);

                d := src[at];
                if d == #char "\"" {
                    at += 1;
                    break;
                }

                if d == #char "\\" {
                    at += 2;
                    continue;
                }

                at += 1;
            }

            if at > src.count fail("unterminated string", tok.start);

            tok.kind = .STRING;
            tok.end = at;
        } else if c == #char "#" && directive_follows(src, at) {
            at += 1;
            while at < src.count && (src[at] == #char " " || src[at] == #char "\t") at += 1;

            name_start := at;

            lex_ident(src, *at);
            name := slice(src, name_start, at - name_start);
            if name == "string" {
                ok, body := lex_here_string(src, *at);
                if !ok fail("unterminated here-string, or text after its terminator name", tok.start);
                tok.kind = .HERE_STRING;
                tok.body = body;
            } else {
                tok.kind = .DIRECTIVE;
            }

            tok.end = at;
        } else if c == #char "@" {
            at += 1;
            if at < src.count && src[at] == #char "\"" {
                at += 1;

                while true {
                    if at >= src.count fail("unterminated note", tok.start);

                    d := src[at];
                    if d == #char "\"" {
                        at += 1;
                        break;
                    }

                    if d == #char "\\" {
                        at += 2;
                        continue;
                    }

                    at += 1;
                }
            } else {
                // The text ends at whitespace or at a closing bracket the note did not open, as in
                // the compiler's lexer; `,` and `;` are part of it. A `(`, `[` or `{` starts a group that runs to
                // its closer on the same line, spaces and strings included.
                closers: [..] u8;

                defer array_free(closers);

                while at < src.count {
                    d := src[at];

                    if closers.count == 0 {
                        if d == #char " " || d == #char "\t" || d == #char "\n" || d == #char "\r" || d == 0x0c break;
                        if d == #char ")" || d == #char "]" || d == #char "}" break;
                    } else if d == #char "\n" {
                        break;
                    }

                    if d == #char "(" {
                        array_add(*closers, #char ")");
                    } else if d == #char "[" {
                        array_add(*closers, #char "]");
                    } else if d == #char "{" {
                        array_add(*closers, #char "}");
                    } else if d == #char ")" || d == #char "]" || d == #char "}" {
                        // A closer ends the innermost group of its kind, and any opened inside it.
                        for < closers if it == d {
                            closers.count = it_index;
                            break;
                        }
                    } else if d == #char "\"" {
                        // Quoted text is one piece, whatever it holds, and closes before the note
                        // ends: at whitespace outside brackets, at the line's end inside them.
                        at += 1;

                        while at < src.count && src[at] != #char "\"" && !ends_quote(src[at], closers.count > 0) {
                            if src[at] == #char "\\" && at + 1 < src.count && !ends_quote(src[at + 1], closers.count > 0) at += 1;
                            at += 1;
                        }

                        if at >= src.count || src[at] != #char "\"" fail("unterminated note", tok.start);
                    }

                    at += 1;
                }

                // A group that does not close on its line is refused, as the compiler does.
                if closers.count > 0 fail("unterminated note", tok.start);
            }

            tok.kind = .NOTE;
            tok.end = at;
        } else {
            matched := false;

            for p: PUNCTUATION {
                if at + p.count <= src.count && memcmp(src.data + at, p.data, p.count) == 0 {
                    at += p.count;
                    matched = true;
                    break;
                }
            }

            if !matched fail("unexpected character", at);

            tok.kind = .PUNCT;
            tok.end = at;
        }

        array_add(*result.tokens, tok);
    }

    return result;
}

// Where the block comment that starts at `start` (`/*`) ends, after its closing `*/`; nested
// comments count. The end of the source if it is never closed.
block_comment_end :: (src: string, start: s64) -> s64 {
    i := start;
    depth := 0;

    while i < src.count {
        if i + 1 < src.count && src[i] == #char "/" && src[i + 1] == #char "*" {
            depth += 1;
            i += 2;
        } else if i + 1 < src.count && src[i] == #char "*" && src[i + 1] == #char "/" {
            depth -= 1;
            i += 2;
            if depth == 0 break;
        } else {
            i += 1;
        }
    }

    return i;
}

#scope_file

// Whether `c` leaves a note's quoted text unclosed.
ends_quote :: (c: u8, grouped: bool) -> bool {
    if c == #char "\n" return true;

    return !grouped && (c == #char " " || c == #char "\t" || c == #char "\r" || c == 0x0c);
}

lex_ident :: (src: string, at: *s64) {
    while at.* < src.count && name_continues(src, at.*) at.* += 1;
}

directive_follows :: (src: string, at: s64) -> bool {
    skip := at + 1;
    while skip < src.count && (src[skip] == #char " " || src[skip] == #char "\t") skip += 1;
    return skip < src.count && is_ident_start(src[skip]) && !is_no_break_space(src, skip);
}

// `.5` is a float literal unless the dot continues an expression (`x.5`, `1..5`).
at_leading_dot_float :: (src: string, at: s64) -> bool {
    if src[at] != #char "." || at + 1 >= src.count || !is_digit(src[at + 1]) return false;
    if at == 0 return true;

    prev := src[at - 1];
    if prev == #char ")" return closes_cast(src, at - 1);

    if is_no_break_space(src, at - 2) return true;

    return !(is_ident_char(prev) || prev == #char "]" || prev == #char "." || prev == #char "\"");
}

// Whether the `)` at `close` ends a `cast(...)` or `cast,flag(...)` prefix, which takes an operand
// after it.
closes_cast :: (src: string, close: s64) -> bool {
    depth := 0;
    at := close;

    while true {
        if src[at] == #char ")" {
            depth += 1;
        } else if src[at] == #char "(" {
            depth -= 1;
            if depth == 0 break;
        }

        if at == 0 return false;

        at -= 1;
    }

    // Back over the flags, each a name after a comma, to the first name.
    end := before_blanks(src, at);

    while true {
        start := end;
        while start > 0 && is_ident_char(src[start - 1]) && !is_no_break_space(src, start - 2) start -= 1;

        if start == end return false;
        if string.{ end - start, src.data + start } == "cast" return true;

        comma := before_blanks(src, start);
        if comma == 0 || src[comma - 1] != #char "," return false;

        end = before_blanks(src, comma - 1);
    }

    return false;
}

// Where the spaces and tabs that end at `end` start.
before_blanks :: (src: string, end: s64) -> s64 {
    start := end;

    for 0..end {
        if start > 0 && (src[start - 1] == #char " " || src[start - 1] == #char "\t") {
            start -= 1;
        } else if is_no_break_space(src, start - 2) {
            start -= 2;
        } else {
            break;
        }
    }

    return start;
}

lex_number :: (src: string, at: *s64) {
    i := at.*;

    peek :: (n: s64) -> u8 #expand {
        if `i + n < `src.count return `src[`i + n];
        return 0;
    }

    if src[i] == #char "0" {
        p := peek(1);
        if p == #char "x" || p == #char "X" || p == #char "b" || p == #char "B" || p == #char "h" || p == #char "H" {
            i += 2;
            while i < src.count && (is_hex_digit(src[i]) || src[i] == #char "_") i += 1;
            at.* = i;
            return;
        }
    }

    is_float := false;

    while i < src.count {
        c := src[i];
        if is_digit(c) || c == #char "_" {
            i += 1;
        } else if c == #char "." && !is_float && is_digit(peek(1)) {
            is_float = true;
            i += 1;
        } else if c == #char "." && !is_float && peek(1) != #char "." && (!is_ident_start(peek(1)) || is_no_break_space(src, i + 1)) {
            is_float = true;
            i += 1;
        } else if (c == #char "e" || c == #char "E") && (is_digit(peek(1)) || ((peek(1) == #char "-" || peek(1) == #char "+") && is_digit(peek(2)))) {
            is_float = true;
            i += 2;
        } else {
            break;
        }
    }

    at.* = i;
}

// After `#string`: optional `,cr` / `,\%` flags, the tag, then the body from the next line up
// to a line whose first non-blank text is the tag. The tag may start a later line: blanks,
// line breaks and comments before it are skipped. Leaves `at` after the closing tag and returns
// where the body starts.
lex_here_string :: (src: string, at: *s64) -> ok: bool, body: s64 {
    i := at.*;

    while true {
        i = skip_header_gap(src, i);
        if i >= src.count || src[i] != #char "," break;

        i = skip_header_gap(src, i + 1);

        if i < src.count && src[i] == #char "\\" {
            i += 2;
        } else {
            while i < src.count && name_continues(src, i) i += 1;
        }
    }

    tag_start := i;

    while i < src.count && name_continues(src, i) i += 1;

    tag := slice(src, tag_start, i - tag_start);
    if !tag.count return false, 0;

    // Only blanks may follow the name on its line, as in the compiler.
    while i < src.count && (src[i] == #char " " || src[i] == #char "\t" || src[i] == #char "\r") i += 1;
    if i < src.count && src[i] != #char "\n" return false, 0;

    i += 1;
    body := i;

    while i < src.count {
        line_end := i;
        while line_end < src.count && src[line_end] != #char "\n" line_end += 1;

        indent := i;
        while indent < line_end && (src[indent] == #char " " || src[indent] == #char "\t") indent += 1;

        rest := slice(src, indent, line_end - indent);
        if begins_with(rest, tag) && (rest.count == tag.count || !name_continues(rest, tag.count)) {
            at.* = indent + tag.count;
            return true, body;
        }

        i = line_end + 1;
    }

    return false, 0;
}

// Skips whitespace, line breaks and comments (`/* */` nests) from `i`, returning where the
// next other character is.
skip_header_gap :: (src: string, start: s64) -> s64 {
    i := start;
    while i < src.count {
        c := src[i];
        if c == #char " " || c == #char "\t" || c == #char "\r" || c == #char "\n" {
            i += 1;
        } else if c == #char "/" && i + 1 < src.count && src[i + 1] == #char "/" {
            while i < src.count && src[i] != #char "\n" i += 1;
        } else if c == #char "/" && i + 1 < src.count && src[i + 1] == #char "*" {
            i = block_comment_end(src, i);
        } else {
            break;
        }
    }

    return i;
}
