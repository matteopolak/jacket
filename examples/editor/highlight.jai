// Syntax colouring for Jai source, one line at a time: comments, strings, numbers, keywords, directives,
// notes, operators and the names declared with `::`, each in the colour the theme gives its role. It is a
// lexical approximation (a block comment or a multi-line string that spans lines is coloured only on the
// line it starts), which is what a small editor needs; the language server would give exact tokens.

KEYWORDS :: string.["if", "else", "then", "for", "while", "return", "break", "continue", "case", "defer", "using", "cast", "xx", "struct", "enum", "enum_flags", "union", "inline", "remove", "push_context", "it", "it_index", "context", "ifx", "size_of", "type_of", "initializer_of"];
CONSTANT_NAMES :: string.["true", "false", "null"];
TYPE_NAMES :: string.["int", "float", "float32", "float64", "bool", "string", "void", "u8", "u16", "u32", "u64", "s8", "s16", "s32", "s64", "Type", "Any", "Code"];
TYPE_DECLARATIONS :: string.["struct", "enum", "enum_flags", "union"];

// The procedure the editor widget calls for each visible line. `data` is the `Document` shown, or null: the language
// server's semantic tokens in it come first, so they win over the lexical colours after them.
highlight_jai :: (line: string, line_start: int, data: *void, spans: *[..] Highlight_Span) {
    t := theme();

    if data semantic_spans(cast(*Document) data, line_start, line, t, spans);

    i := 0;

    while i < line.count {
        c := line.data[i];

        if c == #char "/" && i + 1 < line.count && line.data[i + 1] == #char "/" {
            array_add(spans, .{ i, line.count, t.syntax_comment });
            return;
        }

        if c == #char "\"" {
            end := i + 1;

            while end < line.count && line.data[end] != #char "\"" {
                if line.data[end] == #char "\\" end += 1;
                end += 1;
            }

            end = min(end + 1, line.count);
            array_add(spans, .{ i, end, t.syntax_string });
            i = end;
            continue;
        }

        if number_char(c) || (c == #char "." && i + 1 < line.count && number_char(line.data[i + 1]) && (i == 0 || !is_word(line.data[i - 1]))) {
            end := i + 1;
            while end < line.count && (is_word(line.data[end]) || line.data[end] == #char ".") end += 1;

            array_add(spans, .{ i, end, t.syntax_number });
            i = end;
            continue;
        }

        if c == #char "#" || c == #char "@" || is_word(c) {
            end := i + 1;
            while end < line.count && is_word(line.data[end]) end += 1;

            word := string.{ end - i, line.data + i };

            add_span(spans, i, end, word_color(t, word, line, end), t);

            i = end;
            continue;
        }

        if operator_char(c) || punctuation_char(c) {
            symbol := operator_char(c);
            end := i + 1;

            while end < line.count && operator_char(line.data[end]) == symbol && (symbol || punctuation_char(line.data[end])) end += 1;

            add_span(spans, i, end, ifx symbol then t.syntax_operator else t.syntax_punctuation, t);
            i = end;
            continue;
        }

        i += 1;
    }
}

#scope_file

number_char :: (c: u8) -> bool {
    return c >= #char "0" && c <= #char "9";
}

is_word :: (c: u8) -> bool {
    return number_char(c) || (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || c == #char "_" || c >= 0x80;
}

operator_char :: (c: u8) -> bool {
    return c == #char "+" || c == #char "-" || c == #char "*" || c == #char "/" || c == #char "%" || c == #char "=" || c == #char "<" || c == #char ">" || c == #char "!" || c == #char "&" || c == #char "|" || c == #char "^" || c == #char "~" || c == #char "?" || c == #char ":";
}

punctuation_char :: (c: u8) -> bool {
    return c == #char "(" || c == #char ")" || c == #char "[" || c == #char "]" || c == #char "{" || c == #char "}" || c == #char ";" || c == #char "," || c == #char ".";
}

// A span for `[from, to)`, except in the colour of plain text, which the widget already draws.
add_span :: (spans: *[..] Highlight_Span, from: int, to: int, color: Color, t: *Theme) {
    if color.a > 0 && color != t.text array_add(spans, .{ from, to, color });
}

// The colour of a word, or a transparent colour for one with no role of its own.
word_color :: (t: *Theme, word: string, line: string, end: int) -> Color {
    if word.data[0] == #char "#" return ifx word.count > 1 then t.syntax_directive else Color.{};
    if word.data[0] == #char "@" return ifx word.count > 1 then t.syntax_decorator else Color.{};

    for KEYWORDS if it == word return t.syntax_keyword;
    for CONSTANT_NAMES if it == word return t.syntax_constant;
    for TYPE_NAMES if it == word return t.syntax_type;

    // `name :: ...` declares a procedure, a type or a constant, and `name := ...` a variable.
    rest := end;
    while rest < line.count && line.data[rest] == #char " " rest += 1;

    if rest + 1 < line.count && line.data[rest] == #char ":" {
        if line.data[rest + 1] == #char "=" return t.syntax_variable;

        if line.data[rest + 1] == #char ":" return declared_color(t, line, rest + 2);
    }

    return t.syntax_variable;
}

// The colour of a name declared with `::`, from what follows the colons.
declared_color :: (t: *Theme, line: string, from: int) -> Color {
    at := from;
    while at < line.count && line.data[at] == #char " " at += 1;

    if at < line.count && line.data[at] == #char "(" return t.syntax_function;

    end := at;
    while end < line.count && is_word(line.data[end]) end += 1;

    word := string.{ end - at, line.data + at };

    for TYPE_DECLARATIONS if it == word return t.syntax_type;

    return t.syntax_constant;
}
