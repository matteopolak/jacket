// The formatter: re-emits the token stream in one canonical layout.
//
// Two passes. `plan_lines` decides where lines break: the source's own line breaks, plus the
// canonical ones (one statement per line, block bodies on their own lines, a `{` or `else`
// joined to the line before it). The emit loop then writes each line with computed indentation,
// and exactly zero or one space between two tokens on a line (`spacing_rule`).
// String literals, here-strings, `#asm` bodies and `// jaifmt: off` regions are copied verbatim.
// After formatting, the result is lexed again and must produce the same tokens (see
// `check_equivalent`); otherwise no output is returned.

#scope_module

Format_Result :: struct {
    output: string;
    ok: bool;
    error: Format_Error;
    long_lines: int; // lines over config.max_width in the output
}

format_text :: (src: string, config: Format_Config) -> Format_Result {
    result: Format_Result;
    lexed := lex(src);

    defer array_free(lexed.tokens);

    if lexed.error.count {
        line, column := line_and_column(src, lexed.error_offset);
        result.error = .{ kind = .SYNTAX, message = lexed.error, line = line, column = column };
        return result;
    }

    f: Formatter;
    f.src = src;
    f.tokens = lexed.tokens;
    f.config = config;
    f.case_indent = resolved_case_indent(config);
    f.case_body_indent = resolved_case_body_indent(config);
    f.newline = ifx uses_crlf(src) then "\r\n" else "\n";

    too_deep := nesting_limit_offset(*f);

    if too_deep >= 0 {
        line, column := line_and_column(src, too_deep);
        result.error = .{ kind = .TOO_DEEP, message = tprint("code is nested too deeply (more than % levels)", MAX_NESTING), line = line, column = column };
        return result;
    }

    // A list written over several lines without a trailing comma is joined onto one line, unless
    // the joined line is too wide. Those lists are found while writing, so the file is written
    // again with them left as written (`f.denied`) until no joined line is too wide.
    array_resize(*f.denied, lexed.tokens.count);
    defer array_free(f.denied);

    for 1..lexed.tokens.count + 1 {
        f.retry = false;
        f.error_line = 0;
        f.error_column = 0;
        f.prev_sig = -1;
        f.line_new = 0;
        f.line_orig = 0;
        f.column = 0;
        f.emitted_any = false;
        f.operator_decl = false;
        f.joined_open = -1;
        f.code_width = 0;

        init_string_builder(*f.out, src.count + src.count / 8 + 64);

        ok, message := run(*f);
        if !ok {
            free_buffers(*f.out);
            result.error = .{ kind = .SYNTAX, message = message, line = f.error_line, column = f.error_column };
            return result;
        }

        if !f.retry break;

        free_buffers(*f.out);
    }

    result.output = builder_to_string(*f.out);
    free_buffers(*f.out);

    equivalent, why := check_equivalent(src, result.output);
    if !equivalent {
        result.error = .{ kind = .INTERNAL, message = tprint("internal error: formatting would change the token stream (%); file left unchanged", why) };
        free(result.output);
        result.output = "";
        return result;
    }

    if config.format_doc_examples {
        documented, changed := format_doc_examples_in(result.output, config, f.newline);

        if changed && same_code_tokens(result.output, documented) {
            free(result.output);
            result.output = documented;
        } else {
            free(documented);
        }
    }

    result.long_lines = long_line_count(result.output, config.max_width);
    result.ok = true;

    return result;
}

// Most brackets that may be open at once. Planning the blank lines between statements recurses
// into every block, so deeper input would overflow the stack; the compiler refuses nesting past
// the same depth.
MAX_NESTING :: 1000;

// Where the bracket that opens level `MAX_NESTING + 1` starts, or -1 when the input is shallower.
nesting_limit_offset :: (f: *Formatter) -> int {
    depth := 0;

    for *f.tokens {
        if it.kind != .PUNCT continue;

        text := text_of(f, it_index);

        if is_opener(text) {
            depth += 1;
            if depth > MAX_NESTING return it.start;
        } else if depth > 0 && (text == "}" || text == ")" || text == "]") {
            depth -= 1;
        }
    }

    return -1;
}

// Lexes both texts and compares them: identical tokens (kind and text) in the same order, the
// same comments up to whitespace, the same adjacency inside directive flags, and a line break
// before the same tokens, except where the parser never looks at line breaks
// (`break_change_allowed`).
check_equivalent :: (before: string, after: string) -> bool, string {
    a := lex(before);

    defer array_free(a.tokens);
    b := lex(after);

    defer array_free(b.tokens);
    if a.error.count return false, tprint("input does not lex: %", a.error);

    if b.error.count {
        line, column := line_and_column(after, b.error_offset);
        return false, tprint("output does not lex at %:%: %", line, column, b.error);
    }

    zone := directive_zone(a.tokens, before);

    defer array_free(zone);

    ia := 0;
    ib := 0;
    end_a: s64 = 0;
    end_b: s64 = 0;
    first := true;
    prev_a := -1;
    prev_b := -1;

    while true {
        // Comments, in order, must survive (whitespace inside them may change).
        while a.tokens[ia].kind == .LINE_COMMENT || a.tokens[ia].kind == .BLOCK_COMMENT {
            ta := a.tokens[ia];
            tb := b.tokens[ib];

            if tb.kind != ta.kind || !same_ignoring_whitespace(token_text(before, ta), token_text(after, tb)) {
                line, column := line_and_column(before, ta.start);
                return false, tprint("comment at %:% changed", line, column);
            }

            ia += 1;
            ib += 1;
        }

        if b.tokens[ib].kind == .LINE_COMMENT || b.tokens[ib].kind == .BLOCK_COMMENT {
            line, column := line_and_column(after, b.tokens[ib].start);
            return false, tprint("unexpected comment at output %:%", line, column);
        }

        ta := a.tokens[ia];
        tb := b.tokens[ib];
        text_a := token_text(before, ta);
        text_b := token_text(after, tb);

        if ta.kind != tb.kind || text_a != text_b {
            line, column := line_and_column(before, ta.start);
            return false, tprint("token `%` at %:% became `%`", text_a, line, column, text_b);
        }

        if ta.kind == .EOF break;

        // Like the compiler's lexer, the first token always counts as starting a line.
        break_a := first || contains_newline(before, end_a, ta.start);
        break_b := first || contains_newline(after, end_b, tb.start);

        first = false;

        if break_a != break_b && !break_change_allowed(before, a.tokens, prev_a, ia, break_a) {
            line, column := line_and_column(before, ta.start);
            return false, tprint("line break before `%` at %:% changed", text_a, line, column);
        }

        if prev_a >= 0 && adjacency_matters(zone, a.tokens, before, prev_a, ia) {
            tight_a := prev_a == ia - 1 && ta.ws_start == ta.start;
            tight_b := prev_b == ib - 1 && tb.ws_start == tb.start;

            if tight_a != tight_b {
                line, column := line_and_column(before, ta.start);
                return false, tprint("spacing before `%` at %:% (after a directive) changed", text_a, line, column);
            }
        }

        prev_a = ia;
        prev_b = ib;
        end_a = ta.end;
        end_b = tb.end;
        ia += 1;
        ib += 1;
    }

    return true, "";
}

// The parser looks at line breaks in a few places only: a line starting with `*`, `-`, `+` or
// `<<` right after a `}` begins a new statement, and a directive on a new line ends a
// declaration's flags. A break may therefore be added or removed after a block's `{`, after `;`
// (not before a note, which attaches to the declaration), before `}`, between `}` and a word
// (`} else`, a statement after a block) and after a note; and removed before a `{` (joining it
// to its header). Lists move their items: a break may also change after `,` and after an opening
// bracket, and before `)` and `]`. `current` and `previous` are code tokens of `src`; `removed`: `src` has the break.
break_change_allowed :: (src: string, tokens: [] Tok, previous: int, current: int, removed: bool) -> bool {
    tok := tokens[current];
    if tok.kind == .PUNCT {
        text := token_text(src, tok);
        if text == "}" || text == ")" || text == "]" return true;
        if text == "{" && removed return true;
    }

    if previous < 0 return false;

    prev := tokens[previous];
    if prev.kind == .NOTE return true;
    if prev.kind != .PUNCT return false;

    text := token_text(src, prev);
    if text == "{" || text == ".{" || text == "(" || text == "[" || text == ".[" || text == "," return true;
    if text == ";" return tok.kind != .NOTE;
    if text == "}" return tok.kind == .IDENT;

    return false;
}

// Tokens after which the parser looks at exact adjacency: a directive and the flags written
// against it (`#library,system`, `#type, distinct`, `#insert,scope(x)`, `#location(x)`). The
// formatter keeps whether these touch (see `Spacing.PRESENCE`).
directive_zone :: (tokens: [] Tok, src: string) -> [..] bool {
    zone: [..] bool;

    array_resize(*zone, tokens.count);
    // Set before the loop: the flags of a directive that starts the file are read from zone[0].
    if tokens.count && tokens[0].kind == .DIRECTIVE zone[0] = true;

    for i: 1..tokens.count - 1 {
        t := tokens[i];
        if t.kind == .DIRECTIVE {
            zone[i] = true;
        } else if zone[i - 1] {
            text := token_text(src, t);
            previous := tokens[i - 1];

            if t.kind == .PUNCT && (text == "," || text == "(") && t.ws_start == t.start {
                zone[i] = true;
            } else if t.kind == .IDENT && previous.kind == .PUNCT && token_text(src, previous) == "," {
                zone[i] = true;
            }
        }
    }

    return zone;
}

// Within a directive's flags, whether `previous` and `current` touch is meaningful: before a
// `,` or `(`, and after a flag `,`. (`#c_call ;` may still become `#c_call;`.)
adjacency_matters :: (zone: [] bool, tokens: [] Tok, src: string, previous: int, current: int) -> bool {
    if !zone[previous] return false;

    if tokens[current].kind == .PUNCT {
        text := token_text(src, tokens[current]);
        if text == "," || text == "(" return true;
    }

    return tokens[previous].kind == .PUNCT && token_text(src, tokens[previous]) == ",";
}

line_and_column :: (src: string, offset: s64) -> line: int, column: int {
    line := 1;
    column := 1;

    for i: 0..min(offset, src.count) - 1 {
        if src[i] == #char "\n" {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }

    return line, column;
}

token_text :: (src: string, tok: Tok) -> string {
    if tok.kind == .HERE_STRING return here_string_text(src, tok);
    return slice(src, tok.start, tok.end - tok.start);
}

// A here-string as written out: the blanks that end a header line are outside the literal, so
// they are dropped (comments in the header keep their inner text). The body is unchanged.
here_string_text :: (src: string, tok: Tok) -> string {
    whole := slice(src, tok.start, tok.end - tok.start);
    out: [..] u8;

    out.allocator = temp;
    i := tok.start;

    while i < tok.body {
        c := src[i];

        if c == #char "/" && i + 1 < tok.body && src[i + 1] == #char "/" {
            // A line comment: copied to its last non-blank character, so `/*` inside it is text.
            end := i;
            while end < tok.body && src[end] != #char "\n" && src[end] != #char "\r" end += 1;

            while end > i + 2 && (src[end - 1] == #char " " || src[end - 1] == #char "\t") end -= 1;

            while i < end {
                array_add(*out, src[i]);
                i += 1;
            }
        } else if c == #char "/" && i + 1 < tok.body && src[i + 1] == #char "*" {
            end := block_comment_end(src, i);
            while i < end {
                array_add(*out, src[i]);
                i += 1;
            }
        } else if c == #char " " || c == #char "\t" {
            run := i;
            while run < tok.body && (src[run] == #char " " || src[run] == #char "\t") run += 1;

            if run < tok.body && src[run] != #char "\n" && src[run] != #char "\r" {
                while i < run {
                    array_add(*out, src[i]);
                    i += 1;
                }
            } else {
                i = run;
            }
        } else {
            array_add(*out, c);
            i += 1;
        }
    }

    if out.count == tok.body - tok.start return whole;

    for slice(src, tok.body, tok.end - tok.body) array_add(*out, it);

    return string.{ out.count, out.data };
}

Frame :: struct {
    open: string; // "{", "(", "[", ".{", ".["; "" for the file itself
    open_offset: int; // byte offset of the opener in the source
    block: bool; // a `{` that ends its line: its lines are indented one level
    switch_block: bool; // `if x == {`: `case` lines and their statements
    seen_case: bool;
    is_cast: bool; // `cast(T)`: what follows the `)` is an operand
    is_index: bool; // `a[i]` rather than an array type `[N] T`
    colons: int; // `:` seen in the current declaration (the second one is spaced)
    line_new: int; // output indentation / source column of the line holding the opener
    line_orig: int;
    open_new: int; // output / source column of the opener itself
    open_orig: int;
    base: int; // output indentation of the closing `}` of a block
    content: int; // output indentation of a statement inside a block
    stmt_new: int; // the current statement's first line, output / source indentation
    stmt_orig: int;
    item_new: int; // the last item of a list with a trailing comma that starts a line, output / source column
    item_orig: int;
    has_item: bool;
}

Context_Kind :: enum u8 {
    OPERATOR;
    OPERAND;
    UNKNOWN;
}

Formatter :: struct {
    src: string;
    tokens: [] Tok;
    config: Format_Config;
    case_indent: int;
    case_body_indent: int;
    newline: string;
    error_line: int; // where `run` stopped, for an error that has a place
    error_column: int;
    out: String_Builder;

    frames: [..] Frame;
    verbatim: [..] bool;
    zone: [..] bool; // see directive_zone
    breaks: [..] s32; // line breaks to write before each token (plan_lines)
    columns: [..] s32; // each token's column in the source (tabs count 4)
    last_on_line: [..] bool; // in the output
    layout: [..] Layout; // lists laid out by their trailing comma (plan_lists)
    joined: [..] bool; // an opener whose list is written on one line (plan_lists)
    denied: [..] bool; // a joined list that did not fit, so it keeps its line breaks (see format_text)
    retry: bool; // a joined list did not fit: write the file again
    code_width: int; // output column after the last code token written
    joined_open := -1; // the outermost joined list on the output line being written
    literal_brace: [..] bool; // a `{` that opens a struct literal written without the dot
    operand_end: [..] Context_Kind; // what an operator after token i would follow
    prev_sig := -1; // previous non-comment token
    line_new: int; // indentation of the output line being written
    line_orig: int; // source column of that line's first token
    column: int; // output column after the text written so far
    emitted_any := false;
    operator_decl := false; // between `operator` and `::`: spacing copied verbatim
}

KEYWORDS_BEFORE_OPERAND :: string.[
    "if", "ifx", "then", "else", "case", "return", "while", "for", "xx", "cast", "using", "defer",
    "inline", "no_inline", "push_context", "struct", "union", "enum", "enum_flags", "operator", "remove", "break", "continue", "interface",
    "size_of", "type_of", "type_info", "initializer_of", "is_constant", "code_of", "auto_cast",
];

// Keywords that take a space before `(` or `[` (`if (x)`, `xx (a + b)`); other words are calls,
// indexing or type constructors (`foo(x)`, `cast(T)`, `size_of(T)`, `struct(N: int)`).
KEYWORDS_BEFORE_PAREN :: string.[
    "if", "ifx", "while", "for", "return", "then", "else", "case", "defer", "xx", "auto_cast",
    "using", "push_context", "inline", "no_inline", "remove",
];

// Directives that are values themselves (`#line - 1`); after any other directive an operator
// is a prefix (`#type *int`, `#run -x`).
OPERAND_DIRECTIVES :: string.["line", "file", "filepath", "this", "caller_location", "caller_code", "compile_time"];

// Assignment, declaration, comparison and logic operators always get a space on both sides.
SPACED_OPERATORS :: string.[
    "=", ":=", "::", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "<<=", ">>=", "<<<=", ">>>=", "&&=", "||=", "->", "=>",
];

// Operators that are always binary, spaced on both sides.
BINARY_OPERATORS :: string.["/", "%", "|", "^", ">>", "<<<", ">>>"];

// Binary after an operand (spaced), prefix otherwise (attached to their operand). `<` and `>`
// are only prefix as the `for <` flag.
AMBIGUOUS_OPERATORS :: string.["-", "+", "*", "&", "<<", "<", ">"];

text_of :: inline (f: *Formatter, i: int) -> string {
    return token_text(f.src, f.tokens[i]);
}

is_punct :: inline (f: *Formatter, i: int, text: string) -> bool {
    return i >= 0 && f.tokens[i].kind == .PUNCT && text_of(f, i) == text;
}

is_ident :: inline (f: *Formatter, i: int, text: string) -> bool {
    return i >= 0 && f.tokens[i].kind == .IDENT && text_of(f, i) == text;
}

is_comment :: inline (f: *Formatter, i: int) -> bool {
    k := f.tokens[i].kind;
    return k == .LINE_COMMENT || k == .BLOCK_COMMENT;
}

is_opener :: inline (text: string) -> bool {
    return text == "{" || text == "(" || text == "[" || text == ".{" || text == ".[";
}

one_of :: (text: string, list: [] string) -> bool {
    for list if it == text return true;
    return false;
}

directive_name :: (f: *Formatter, i: int) -> string {
    text := text_of(f, i);
    at := 1;
    while at < text.count && (text[at] == #char " " || text[at] == #char "\t") at += 1;
    return slice(text, at, text.count - at);
}

uses_crlf :: (src: string) -> bool {
    crlf := 0;
    lf := 0;

    for i: 0..src.count - 1 {
        if src[i] == #char "\n" {
            lf += 1;
            if i > 0 && src[i - 1] == #char "\r" crlf += 1;
        }
    }

    return lf > 0 && crlf * 2 > lf;
}

contains_newline :: (src: string, from: s64, to: s64) -> bool {
    for i: from..to - 1 if src[i] == #char "\n" return true;
    return false;
}

same_ignoring_whitespace :: (a: string, b: string) -> bool {
    i := 0;
    j := 0;

    while true {
        while i < a.count && is_blank(a[i]) i += 1;
        while j < b.count && is_blank(b[j]) j += 1;
        if i >= a.count || j >= b.count return i >= a.count && j >= b.count;
        if a[i] != b[j] return false;

        i += 1;
        j += 1;
    }

    return false;
}

is_blank :: inline (c: u8) -> bool {
    return c == #char " " || c == #char "\t" || c == #char "\n" || c == #char "\r";
}

long_line_count :: (text: string, max_width: int) -> int {
    count := 0;
    width := 0;

    for text {
        c := it;
        if c == #char "\n" {
            if width > max_width count += 1;
            width = 0;
        } else if c != #char "\r" && (c & 0xC0) != 0x80 {
            width += 1; // counts code points, not bytes
        }
    }

    if width > max_width count += 1;

    return count;
}

comment_marker :: (f: *Formatter, i: int, word: string) -> bool {
    if f.tokens[i].kind != .LINE_COMMENT return false;
    text := trim(slice(text_of(f, i), 2, text_of(f, i).count - 2));
    if !begins_with(text, "jaifmt:") return false;
    return trim(slice(text, 7, text.count - 7)) == word;
}

// Marks tokens copied byte for byte: `// jaifmt: off` ... `// jaifmt: on` and `#asm` bodies.
mark_verbatim :: (f: *Formatter) {
    n := f.tokens.count;

    array_resize(*f.verbatim, n);
    i := 0;
    while i < n {
        if comment_marker(f, i, "off") {
            j := i + 1;
            while j < n && f.tokens[j].kind != .EOF {
                f.verbatim[j] = true;
                if comment_marker(f, j, "on") break;
                j += 1;
            }

            i = j + 1;
            continue;
        }

        if f.tokens[i].kind == .DIRECTIVE && directive_name(f, i) == "asm" {
            j := i + 1;
            while j < n && f.tokens[j].kind != .EOF && !is_punct(f, j, "{") && !is_punct(f, j, ";") j += 1;

            if is_punct(f, j, "{") {
                depth := 0;
                k := j;

                while k < n && f.tokens[k].kind != .EOF {
                    if is_punct(f, k, "{") || is_punct(f, k, ".{") depth += 1;

                    if is_punct(f, k, "}") {
                        depth -= 1;
                        if depth == 0 break;
                    }

                    if k > j f.verbatim[k] = true;

                    k += 1;
                }

                i = k + 1;
                continue;
            }
        }

        i += 1;
    }
}

// The source column of every token, counted like the lexer counts indentation.
mark_columns :: (f: *Formatter) {
    array_resize(*f.columns, f.tokens.count);
    at: s64 = 0;
    if f.src.count >= 3 && f.src[0] == 0xEF && f.src[1] == 0xBB && f.src[2] == 0xBF at = 3;

    column: s32 = 0;

    for tok, i: f.tokens {
        while at < tok.start {
            c := f.src[at];
            if c == #char "\n" {
                column = 0;
            } else if c == #char "\t" {
                column += 4;
            } else if c != #char "\r" && c != 0x0b && c != 0x0c && (c & 0xC0) != 0x80 {
                column += 1;
            }

            at += 1;
        }

        f.columns[i] = column;
    }
}

// Is token i the last code on its output line (only comments may follow it)?
mark_line_ends :: (f: *Formatter) {
    n := f.tokens.count;

    array_resize(*f.last_on_line, n);

    for i: 0..n - 2 {
        j := i + 1;
        while f.tokens[j].kind == .BLOCK_COMMENT && f.breaks[j] == 0
            && !contains_newline(f.src, f.tokens[j].start, f.tokens[j].end) j += 1;

        t := f.tokens[j];

        f.last_on_line[i] = f.breaks[j] > 0 || t.kind == .EOF || t.kind == .LINE_COMMENT
            || (t.kind == .BLOCK_COMMENT && f.breaks[j] == 0);
    }
}

// Decides the line structure of the output: `f.breaks[i]` is the number of line breaks before
// token i (0: same line). It starts as the source's and then:
// - with brace-style = "same_line", a `{` that opens a block moves up to its header, and `else`
//   moves up to the `}` before it;
// - every non-empty `{ ... }` block gets its body on lines of its own (`{}` stays, `{\n}`
//   becomes `{}`), and a statement after its `}` on the same line moves down;
// - statements separated by `;` in a block go on lines of their own, except that a `case`
//   label keeps one simple statement after it (`case .A; return 1;`, `case 2; #through;`).
// Trailing comments stay where they are. Unbalanced input is left to the emit pass to report.
plan_lines :: (f: *Formatter) {
    n := f.tokens.count;

    array_resize(*f.breaks, n);
    for i: 0..n - 1 f.breaks[i] = f.tokens[i].newlines;

    partner: [..] int; // the matching bracket
    enclosing: [..] int; // the innermost open bracket around each token, -1 at the top level
    ends_case: [..] bool; // a `;` that ends a `case` label

    defer array_free(partner);
    defer array_free(enclosing);
    defer array_free(ends_case);
    array_resize(*partner, n);
    array_resize(*enclosing, n);
    array_resize(*ends_case, n);

    open: [..] int;
    statement: [..] int; // first token of the current statement, per bracket level

    defer array_free(open);
    defer array_free(statement);
    array_add(*statement, -1);

    for i: 0..n - 1 {
        partner[i] = -1;
        enclosing[i] = ifx open.count then open[open.count - 1] else -1;
        tok := f.tokens[i];
        if tok.kind == .EOF break;
        if is_comment(f, i) continue;

        level := statement.count - 1;
        if statement[level] < 0 statement[level] = i;
        if tok.kind != .PUNCT continue;

        text := text_of(f, i);
        if is_opener(text) {
            array_add(*open, i);
            array_add(*statement, -1);
        } else if text == "}" || text == ")" || text == "]" {
            if !open.count || !closes(text_of(f, open[open.count - 1]), text) return;

            o := pop(*open);

            pop(*statement);
            partner[o] = i;
            partner[i] = o;
            if text_of(f, o) == "{" statement[statement.count - 1] = -1;
        } else if text == ";" {
            ends_case[i] = is_ident(f, statement[level], "case");
            statement[level] = -1;
        }
    }

    if open.count return;

    array_resize(*f.literal_brace, n);

    for o: 0..n - 1 {
        if is_punct(f, o, "{") && !f.verbatim[o] && partner[o] > o {
            f.literal_brace[o] = opens_dotless_literal(f, o, partner[o], enclosing);
        }
    }

    if f.config.brace_style == .SAME_LINE {
        for i: 1..n - 1 {
            if f.breaks[i] == 0 || f.verbatim[i] || f.verbatim[i - 1] || is_comment(f, i - 1) continue;
            if is_punct(f, i, "{") && joins_header(f, i - 1) f.breaks[i] = 0;
            if is_ident(f, i, "else") && is_punct(f, i - 1, "}") f.breaks[i] = 0;
            // A flag is written against its keyword: no break stays after its comma.
            if is_punct(f, i - 1, ",") && is_flag_comma(f, i - 1) f.breaks[i] = 0;
        }
    }

    for o: 0..n - 1 {
        if !is_punct(f, o, "{") || f.verbatim[o] || f.verbatim[o + 1] continue; // `#asm { ... }` stays
        if f.literal_brace[o] continue; // a value, laid out like `.{`

        c := partner[o];
        if c == o + 1 {
            f.breaks[c] = 0;
            continue;
        }

        if !trailing_comment(f, o + 1) f.breaks[o + 1] = max(f.breaks[o + 1], 1);
        if !f.verbatim[c] f.breaks[c] = max(f.breaks[c], 1);

        next := c + 1;
        if f.tokens[next].kind == .IDENT && f.breaks[next] == 0 && !f.verbatim[next]
            && !is_ident(f, next, "else") && !is_ident(f, next, "then") {
            f.breaks[next] = 1;
        }
    }

    for s: 0..n - 1 {
        if !is_punct(f, s, ";") || f.verbatim[s] continue;

        e := enclosing[s];
        if e >= 0 && !is_punct(f, e, "{") continue;

        // Notes on the statement's line belong to it, a block comment before one included.
        j := s + 1;
        k := j;

        while (f.tokens[k].kind == .NOTE || f.tokens[k].kind == .BLOCK_COMMENT) && f.breaks[k] == 0 {
            if f.tokens[k].kind == .NOTE j = k + 1;
            k += 1;
        }

        t := f.tokens[j];
        if t.kind == .EOF || f.breaks[j] > 0 || f.verbatim[j] || trailing_comment(f, j) continue;
        if is_punct(f, j, ";") || is_punct(f, j, "}") continue;
        if ends_case[s] && case_keeps_statement(f, j) continue;

        f.breaks[j] = 1;
    }

    plan_lists(f, partner, enclosing);

    if f.config.blank_lines_between_items separate_items(f, partner, enclosing, 0, n, -1);

    c := f.config;
    if c.blank_line_after_declarations || c.blank_lines_around_blocks || c.blank_line_between_cases || c.blank_line_before_comments || c.blank_line_after_guards || c.blank_line_before_return {
        separate_statements(f, partner, enclosing, 0, n, .FILE, -1);
    }
}

Layout :: enum u8 {
    NONE;
    ITEM; // the first token of a line that starts an item (or a comment above it) of a list
    CLOSER; // the bracket that closes a list laid out one item per line
}

// The lists the programmer lays out: a comma-separated list in `( )`, `[ ]`, `.[ ]`, `.{ }` or a
// dotless `{ }` literal.
// - With a comma after its last item, it is written with one item per line and the closing
//   bracket on a line of its own. The items of an array literal stay on the lines they were
//   written on.
// - Without one, it is joined onto a single line, unless it holds a comment, a block, a line
//   break that is not between two items, or the joined line is wider than `max_width` (see
//   `check_joined_width`). Then it keeps the line breaks it had.
// Inner lists are planned before the lists around them. Only line breaks change.
plan_lists :: (f: *Formatter, partner: [] int, enclosing: [] int) {
    n := f.tokens.count;

    array_resize(*f.layout, n);
    array_resize(*f.joined, n);

    hard: [..] bool; // a line break that a list's trailing comma asks for

    defer array_free(hard);
    array_resize(*hard, n);

    for c: 1..n - 1 {
        o := partner[c];
        if o < 0 || o > c || !is_list_opener(f, o) continue;
        plan_list(f, partner, enclosing, hard, o, c);
    }
}

is_list_opener :: (f: *Formatter, o: int) -> bool {
    if f.verbatim[o] return false;

    text := text_of(f, o);
    return text == "(" || text == "[" || text == ".[" || text == ".{" || (text == "{" && f.literal_brace[o]);
}

// The first token of the item after token `from` (the opener or a comma). A comment that ends
// the line `from` is on belongs to the item before.
first_of_item :: (f: *Formatter, from: int, close: int) -> int {
    k := from + 1;

    for 1..close {
        if k >= close || !trailing_comment(f, k) break;
        k += 1;
    }

    return k;
}

plan_list :: (f: *Formatter, partner: [] int, enclosing: [] int, hard: [] bool, o: int, c: int) {
    starts: [..] int; // the first token of each item
    commas: [..] int; // the commas after the items

    starts.allocator = temp;
    commas.allocator = temp;

    has_comment := false;
    keeps_layout := false; // a block or text over several lines: the list is not joined
    named := false;
    last := -1;
    returns_end := -1; // of the last return list read, whose commas and `=` are its own

    headers: Headers;
    headers.f = f;
    headers.partner = partner;
    headers.enclosing = enclosing;

    for j: o + 1..c - 1 {
        if f.verbatim[j] return;

        if is_comment(f, j) {
            has_comment = true;
            continue;
        }

        last = j;
        t := f.tokens[j];

        if (t.kind == .STRING || t.kind == .HERE_STRING) && contains_newline(f.src, t.start, t.end) keeps_layout = true;
        if is_punct(f, j, "{") && !f.literal_brace[j] && partner[j] > j + 1 keeps_layout = true;
        if enclosing[j] != o continue;
        if j <= returns_end continue;

        if is_punct(f, j, "->") {
            returns_end = return_list_end(*headers, j, in_list(*headers, o), 0);
            if returns_end < 0 return;
            continue;
        }

        if is_punct(f, j, "=") named = true;
        if is_punct(f, j, ",") && !is_flag_comma(f, j) array_add(*commas, j);
    }

    if last < 0 return;

    trailing := commas.count > 0 && last == commas[commas.count - 1];

    array_add(*starts, first_of_item(f, o, c));
    for commas if it != last array_add(*starts, first_of_item(f, it, c));

    if trailing {
        plan_trailing(f, hard, o, c, starts, commas, named);
        return;
    }

    if has_comment || keeps_layout || f.denied[o] || f.zone[o] return;

    for commas if f.zone[it] return;

    // Line breaks may be before an item or the closing bracket, or be where an inner list asked
    // for one.
    broken := f.breaks[c] > 0;
    next := 0;

    for j: o + 1..c - 1 {
        for 1..starts.count {
            if next >= starts.count || starts[next] >= j break;
            next += 1;
        }

        if f.breaks[j] == 0 || hard[j] continue;
        if next >= starts.count || starts[next] != j return;

        broken = true;
    }

    if !broken return;

    for starts f.breaks[it] = 0;

    f.breaks[c] = 0;
    f.joined[o] = true;
}

// A list with a comma after its last item: one item per line. The items of an array literal (no
// named items) stay on the lines they were written on.
plan_trailing :: (f: *Formatter, hard: [] bool, o: int, c: int, starts: [] int, commas: [] int, named: bool) {
    keep_rows := (is_punct(f, o, ".[") || is_punct(f, o, ".{") || is_punct(f, o, "{")) && !named;

    for start, index: starts {
        if keep_rows && index > 0 && f.breaks[start] == 0 continue;

        // Comments above the first code token of the item are lines of their own.
        j := start;

        for start..c - 1 {
            if f.breaks[j] > 0 || j == start {
                f.breaks[j] = max(f.breaks[j], 1);
                f.layout[j] = .ITEM;
                hard[j] = true;
            }

            if !is_comment(f, j) break;

            j += 1;
        }
    }

    // Comments on lines of their own after the last comma.
    for j: first_of_item(f, commas[commas.count - 1], c)..c - 1 {
        if f.breaks[j] > 0 {
            f.layout[j] = .ITEM;
            hard[j] = true;
        }
    }

    f.breaks[c] = max(f.breaks[c], 1);
    f.layout[c] = .CLOSER;
    hard[c] = true;
}

// A file-level declaration or directive (`blank_lines_between_items`): its first and last code
// tokens.
Item :: struct {
    start := -1;
    end: int;
    is_import: bool; // holds a `#import` or `#load` of its own (`#import "A";`, `A :: #import "A";`)
    multi_line: bool;
}

// `blank_lines_between_items`: walks the items whose innermost bracket is `level` (-1: the file;
// otherwise the `{` of a file-level `#if` block, whose items count as file-level too) in tokens
// `from` to `to - 1`, and puts a blank line between two neighbours when either spans lines, or
// when one is an import and the other is not. A `#scope_*` line is not an item: like a comment,
// it belongs to the item below it. Only existing line breaks are deepened, so the token check
// is unaffected.
separate_items :: (f: *Formatter, partner: [] int, enclosing: [] int, from: int, to: int, level: int) {
    previous: Item;
    item: Item;
    k := from;

    while k < to && f.tokens[k].kind != .EOF {
        tok := f.tokens[k];
        if is_comment(f, k) || (item.start < 0 && tok.kind == .DIRECTIVE && begins_with(directive_name(f, k), "scope_")) {
            k += 1;
            continue;
        }

        if item.start < 0 item.start = k;

        done := false;

        if tok.kind == .PUNCT {
            text := text_of(f, k);
            if is_opener(text) && partner[k] > k {
                o := k;
                if text == "{" && is_item_container(f, partner, item.start, o) {
                    separate_items(f, partner, enclosing, o + 1, partner[o], o);
                }

                k = partner[o];
                if text == "{" && !f.literal_brace[o] done = block_ends_item(f, k);
            } else if text == ";" {
                done = true;

                // Notes after the `;` on its line (`x :: #library "m"; @native(external)`) belong to it.
                while f.tokens[k + 1].kind == .NOTE && f.breaks[k + 1] == 0 k += 1;
            }
        }

        item.end = k;

        if done {
            finish_item(f, *item, enclosing, level);
            if previous.start >= 0 separate_pair(f, previous, item);
            previous = item;
            item = .{};
        }

        k += 1;
    }

    if item.start >= 0 {
        finish_item(f, *item, enclosing, level);
        if previous.start >= 0 separate_pair(f, previous, item);
    }
}

finish_item :: (f: *Formatter, item: *Item, enclosing: [] int, level: int) {
    for k: item.start..item.end {
        t := f.tokens[k];

        if k > item.start && f.breaks[k] > 0 item.multi_line = true;

        if (t.kind == .HERE_STRING || t.kind == .STRING || t.kind == .BLOCK_COMMENT) && contains_newline(f.src, t.start, t.end) {
            item.multi_line = true;
        }

        if t.kind == .DIRECTIVE && enclosing[k] == level {
            name := directive_name(f, k);
            if name == "import" || name == "load" item.is_import = true;
        }
    }
}

// Ensures a blank line between items `a` and `b` where the rules ask for one.
separate_pair :: (f: *Formatter, a: Item, b: Item) {
    if a.is_import && b.is_import return;
    if !a.multi_line && !b.multi_line && a.is_import == b.is_import return;
    add_blank_line(f, a.end, b.start);
}

// Puts a blank line between the code ending at token `after` and the code starting at token
// `before`. It goes before the first line after `after`, so comments and `#scope_*` lines
// directly above `before` stay with it. Nothing changes when both share a line, when a blank
// line is already there, or inside `// jaifmt: off`.
add_blank_line :: (f: *Formatter, after: int, before: int) {
    t := after + 1;
    while t <= before && f.breaks[t] == 0 t += 1;
    if t > before || f.verbatim[t] return;
    for j: t..before if f.breaks[j] > 1 return;

    f.breaks[t] = 2;
}

// What a `{ ... }` holds, for the statement-level blank line options.
Block_Kind :: enum u8 {
    FILE; // file-level items (the body of a file-level `#if`)
    DATA; // struct, union and enum members, and the cases of a file-level `#if x == {`
    CODE; // statements: procedure bodies, control flow, `#run`, `#code`, `#if` inside code
    SWITCH; // `if x == {` in code: `case` labels and the statements under them
}

// A statement of a block: its first and last code tokens, and what the blank line options need
// to know about it.
Statement :: struct {
    start := -1;
    end: int;
    is_label: bool; // `case X;`
    is_declaration: bool; // `x := 1;`, `a, b: int;`, `N :: 4;`, a local procedure
    is_assignment: bool; // `x = 1;`, `a.b += 2;`
    is_block: bool; // has a block body and spans several lines
    is_tiny_block: bool; // a block statement of three lines: `if x {`, one line, `}`
    is_guard: bool; // an `if`, `for` or `while` on one line: `if !x return;`
    first_block := -1; // its first `{`, which ends the header
    header_end := -1; // the header is start..header_end - 1: up to the block, or all of a braceless if/for/while
    names_start: int; // the names a declaration declares or an assignment assigns: start..names_end - 1
    names_end: int;
}

// The code block blank line options (`blank_line_after_declarations` and the rest): walks the statements in tokens `from` to `to - 1`, the inside
// of the `{` at `level` (-1: the file), and every block nested in them. In blocks that hold code
// a blank line goes between two neighbouring statements when `statement_wants_blank` says so.
// Like `separate_items` this only deepens line breaks that exist.
separate_statements :: (f: *Formatter, partner: [] int, enclosing: [] int, from: int, to: int, kind: Block_Kind, level: int) {
    statements: [..] Statement;

    defer array_free(statements);
    current: Statement;
    k := from;

    while k < to && f.tokens[k].kind != .EOF {
        tok := f.tokens[k];
        if is_comment(f, k) || (current.start < 0 && tok.kind == .DIRECTIVE && begins_with(directive_name(f, k), "scope_")) {
            k += 1;
            continue;
        }

        if current.start < 0 current.start = k;

        done := false;

        if tok.kind == .PUNCT {
            text := text_of(f, k);
            direct := enclosing[k] == level;

            if text == "{" && !f.literal_brace[k] && partner[k] > k {
                o := k;
                if partner[o] > o + 1 && !f.verbatim[o] {
                    if direct && current.first_block < 0 current.first_block = o;

                    if !f.verbatim[o + 1] { // not `#asm { ... }`
                        child := block_kind(f, partner, enclosing, current.start, o, kind);
                        separate_statements(f, partner, enclosing, o + 1, partner[o], child, o);
                    }
                }

                k = partner[o];
                if direct done = block_ends_item(f, k);
            } else if text == ";" && direct {
                done = !else_follows(f, k);
            }
        }

        current.end = k;

        if done {
            finish_statement(f, enclosing, *current, kind, level);
            array_add(*statements, current);
            current = .{};
        }

        k += 1;
    }

    if current.start >= 0 {
        finish_statement(f, enclosing, *current, kind, level);
        array_add(*statements, current);
    }

    if kind != .CODE && kind != .SWITCH return;

    lines := 0; // the output lines of the body
    for j: from..to - 1 if f.breaks[j] > 0 lines += 1;

    for i: 1..statements.count {
        after: Statement;
        after.start = to; // the `}` that ends the block
        if i < statements.count after = statements[i];
        if statement_wants_blank(f, enclosing, level, statements, i, after, lines <= SHORT_BODY_LINES) add_blank_line(f, statements[i - 1].end, after.start);
    }
}

// A body of this many lines or fewer is short enough to read at a glance: no blank line
// follows its declarations or guards, or goes above its `return`.
SHORT_BODY_LINES :: 4;

// Does an `else` come right after the `;` at `semicolon`? Then a braceless `if x f(); else {`
// goes on past it.
else_follows :: (f: *Formatter, semicolon: int) -> bool {
    next := semicolon + 1;
    while is_comment(f, next) next += 1;
    return is_ident(f, next, "else");
}

// The kind of the block opened by the `{` at `o`, in a statement starting at `start`, inside a
// block of kind `parent`.
block_kind :: (f: *Formatter, partner: [] int, enclosing: [] int, start: int, o: int, parent: Block_Kind) -> Block_Kind {
    for p: start..o - 1 {
        if enclosing[p] == enclosing[o] && f.tokens[p].kind == .IDENT && one_of(text_of(f, p), string.["struct", "union", "enum", "enum_flags"]) return .DATA;
    }

    in_code := parent == .CODE || parent == .SWITCH;
    if is_punct(f, previous_code(f, o), "==") return ifx in_code then Block_Kind.SWITCH else .DATA;
    if !in_code && is_item_container(f, partner, start, o) return parent;

    return .CODE;
}

ASSIGNMENT_OPERATORS :: string.["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "<<<=", ">>>=", "&&=", "||="];

// Words that start a statement which is not an assignment, even when an `=` follows later.
STATEMENT_KEYWORDS :: string.["if", "else", "for", "while", "return", "defer", "using", "case", "push_context", "remove", "break", "continue", "then"];

// Works out what kind of statement `s` is: a case label, a declaration (leading names, then a
// top-level `:`, `:=` or `::`), an assignment, a block statement, and where its header ends.
finish_statement :: (f: *Formatter, enclosing: [] int, s: *Statement, kind: Block_Kind, level: int) {
    first := s.start;
    if kind == .SWITCH && is_ident(f, first, "case") {
        s.is_label = true;
        return;
    }

    k := first;
    while f.tokens[k].kind == .IDENT {
        k += 1;
        if !is_punct(f, k, ",") break;
        k += 1;
    }

    if k > first && (is_punct(f, k, ":") || is_punct(f, k, ":=") || is_punct(f, k, "::")) {
        s.is_declaration = true;
        s.names_start = first;
        s.names_end = k;
    } else if (f.tokens[first].kind == .IDENT && !one_of(text_of(f, first), STATEMENT_KEYWORDS)) || f.tokens[first].kind == .PUNCT {
        j := first;
        while j <= s.end && !(enclosing[j] == level && (is_punct(f, j, ";") || is_punct(f, j, "{"))) {
            if enclosing[j] == level && f.tokens[j].kind == .PUNCT && one_of(text_of(f, j), ASSIGNMENT_OPERATORS) {
                s.is_assignment = true;
                s.names_start = first;
                s.names_end = j;
                break;
            }

            j += 1;
        }
    }

    if s.first_block >= 0 {
        lines := 1;
        for j: first + 1..s.end if f.breaks[j] > 0 lines += 1;
        s.is_block = lines > 1;
        s.is_tiny_block = lines == 3;
    }

    if s.is_block {
        s.header_end = s.first_block;
    } else if is_ident(f, first, "if") || is_ident(f, first, "for") || is_ident(f, first, "while") {
        s.header_end = s.end + 1;
        s.is_guard = true;
    }
}

// Does something in tokens `from` to `to - 1` mention a name that `named` declares or assigns?
// A field after a `.` is not a mention.
mentions_names :: (f: *Formatter, enclosing: [] int, level: int, from: int, to: int, named: Statement) -> bool {
    for h: from..to - 1 {
        if f.tokens[h].kind != .IDENT || is_punct(f, h - 1, ".") continue;

        for q: named.names_start..named.names_end - 1 {
            if enclosing[q] == level && f.tokens[q].kind == .IDENT && !is_punct(f, q - 1, ".") && text_of(f, q) == text_of(f, h) return true;
        }
    }

    return false;
}

// Should a blank line separate statement `i - 1` from statement `i`, `after` (or from the `}` that
// ends the block, when `i` is past the last statement)? Each option asks for it in its own
// cases; the docs list them with their exceptions.
statement_wants_blank :: (f: *Formatter, enclosing: [] int, level: int, statements: [] Statement, i: int, after: Statement, short_body: bool) -> bool {
    before := statements[i - 1];
    closing := i == statements.count;

    // A lone declaration (or an assignment) stays next to the block or `if` that uses its names.
    run := 0; // declarations in a row, ending at `before`

    while run < i && statements[i - 1 - run].is_declaration run += 1;

    cuddles := false;

    if !closing && after.header_end >= 0 && (run == 1 || before.is_assignment) {
        cuddles = mentions_names(f, enclosing, level, after.start, after.header_end, before);
    }

    // A declaration also stays with the assignment that sets what it declared (`r: T; r.x = 1;`).
    initializes := !closing && before.is_declaration && after.is_assignment && mentions_names(f, enclosing, level, after.start, after.names_end, before);

    if f.config.blank_line_after_declarations && !short_body && before.is_declaration && !closing && !after.is_declaration && !after.is_label {
        if !(run == 1 && cuddles) && !initializes return true;
    }

    if f.config.blank_lines_around_blocks && !closing && !before.is_label && !after.is_label && (before.is_block || after.is_block) {
        // Neither does a run of tiny blocks (guards, repeated table entries) fall apart.
        if !(cuddles && after.is_block && !before.is_block) && !(before.is_tiny_block && after.is_tiny_block) return true;
    }

    // A run of guards stays together; whatever follows the last one is set apart.
    if f.config.blank_line_after_guards && !short_body && before.is_guard && !closing && !after.is_guard && !after.is_label return true;

    if f.config.blank_line_before_return && !closing && !before.is_label && is_ident(f, after.start, "return") {
        // In a switch the arm counts, not the whole switch: `case 1; return 2;` stays put.
        arm := i - 1;
        while arm >= 0 && !statements[arm].is_label arm -= 1;

        if arm < 0 {
            if !short_body return true;
        } else {
            lines := 2; // the label's line and the `return`
            for j: statements[arm].start + 1..before.end if f.breaks[j] > 0 lines += 1;
            if lines > SHORT_BODY_LINES return true;
        }
    }

    if f.config.blank_line_between_cases && after.is_label && !closing {
        arm := i - 1;
        while arm >= 0 && !statements[arm].is_label arm -= 1;

        if arm >= 0 && arm < i - 1 {
            for j: statements[arm].start + 1..before.end {
                if f.breaks[j] > 0 return true;
            }
        }
    }

    if f.config.blank_line_before_comments && !before.is_label {
        t := before.end + 1;
        while t < after.start && f.breaks[t] == 0 t += 1;
        if t < after.start && is_comment(f, t) return true;
    }

    return false;
}

// Does the block closed at `close` end its item? Not when `else`, a note or punctuation
// (`;`, `,`) continues it, or when more code follows on the same line.
block_ends_item :: (f: *Formatter, close: int) -> bool {
    next := close + 1;
    broken := false;

    while is_comment(f, next) {
        if f.breaks[next] > 0 broken = true;
        next += 1;
    }

    t := f.tokens[next];
    if t.kind == .EOF return true;
    if !broken && f.breaks[next] == 0 return false;
    if t.kind == .NOTE || is_ident(f, next, "else") || is_ident(f, next, "then") return false;

    return !is_punct(f, next, ";") && !is_punct(f, next, ",");
}

// Is the `{` at `o`, in the item starting at `start`, the body of a file-level `#if` (or its
// `else`), whose contents are file-level items? Not a `#if x == {` switch, and not the body of
// a declaration written under a braceless `#if` (`#if A f :: () {`).
is_item_container :: (f: *Formatter, partner: [] int, start: int, o: int) -> bool {
    if f.tokens[start].kind != .DIRECTIVE || directive_name(f, start) != "if" || f.literal_brace[o] return false;

    p := previous_code(f, o);
    if is_punct(f, p, "==") return false;

    while p >= start {
        t := f.tokens[p];

        if is_comment(f, p) {
            p -= 1;
            continue;
        }

        if t.kind == .PUNCT {
            text := text_of(f, p);
            if (text == ")" || text == "]") && partner[p] >= 0 && partner[p] < p {
                p = partner[p] - 1;
                continue;
            }

            if one_of(text, string.["::", ":=", ":", "=", "->", ";", "{", "}"]) return false;
        } else if t.kind == .IDENT {
            text := text_of(f, p);
            if text == "else" return true;
            if one_of(text, string.["struct", "union", "enum", "enum_flags"]) return false;
        } else if t.kind == .DIRECTIVE {
            name := directive_name(f, p);
            if name == "if" return true;
            if !is_punct(f, p + 1, "(") && !one_of(name, OPERAND_DIRECTIVES) return false;
        }

        p -= 1;
    }

    return false;
}

// `f({1, 2})`, `x = {w, h}`, `return {a, b};`: a brace where a value goes, holding no
// statements, is a struct literal without its dot rather than a block.
opens_dotless_literal :: (f: *Formatter, o: int, close: int, enclosing: [] int) -> bool {
    p := previous_code(f, o);
    value_position := is_ident(f, p, "return");

    for text: string.["(", ",", "=", ":=", "["] if is_punct(f, p, text) value_position = true;
    if !value_position return false;

    for j: o + 1..close - 1 {
        if enclosing[j] == o && is_punct(f, j, ";") return false;
    }

    return true;
}

// The `{` at `previous + 1`, alone on its line, belongs to the code before it (a procedure,
// struct, `if x`, `if x ==` switch, `else`, directive ...), not a new block statement.
joins_header :: (f: *Formatter, previous: int) -> bool {
    t := f.tokens[previous];
    if t.kind == .PUNCT return !one_of(text_of(f, previous), string.[";", "{", "}", ",", "(", "[", ".{", ".["]);

    if t.kind == .DIRECTIVE {
        name := directive_name(f, previous);
        return !begins_with(name, "scope_") && name != "through" && name != "load" && name != "import";
    }

    if t.kind == .NOTE {
        // `} @Note` and `x: int; @Note` end a declaration.
        q := previous;
        while q >= 0 && (f.tokens[q].kind == .NOTE || is_comment(f, q)) q -= 1;
        return q >= 0 && !is_punct(f, q, "}") && !is_punct(f, q, ";");
    }

    return true;
}

// Token i starts comments that end their line (`x := 1; // note`), or i is the line's end.
trailing_comment :: (f: *Formatter, i: int) -> bool {
    if !is_comment(f, i) || f.breaks[i] > 0 return false;

    j := i;
    while is_comment(f, j) && f.breaks[j] == 0 {
        if f.tokens[j].kind == .LINE_COMMENT return true;
        j += 1;
    }

    return f.breaks[j] > 0 || f.tokens[j].kind == .EOF;
}

// After `case X;`, does the rest of the source line hold exactly one simple statement (no
// block), so that it can stay next to its label?
case_keeps_statement :: (f: *Formatter, first: int) -> bool {
    depth := 0;
    j := first;

    while f.tokens[j].kind != .EOF && (j == first || f.breaks[j] == 0) {
        if is_comment(f, j) {
            j += 1;
            continue;
        }

        text := ifx f.tokens[j].kind == .PUNCT then text_of(f, j) else "";
        if text == "{" return false;

        if is_opener(text) {
            depth += 1;
        } else if text == "}" || text == ")" || text == "]" {
            depth -= 1;
            if depth < 0 return false;
        } else if text == ";" && depth == 0 {
            k := j + 1;
            return f.breaks[k] > 0 || f.tokens[k].kind == .EOF || trailing_comment(f, k) || is_punct(f, k, "}");
        }

        j += 1;
    }

    return false;
}

// Appends text to the output and keeps track of the output column.
put :: (f: *Formatter, text: string) {
    append(*f.out, text);
    start := 0;

    for < text {
        if it == #char "\n" {
            start = it_index + 1;
            f.column = 0;
            break;
        }
    }

    for i: start..text.count - 1 if (text[i] & 0xC0) != 0x80 f.column += 1;
}

run :: (f: *Formatter) -> bool, string {
    mark_verbatim(f);
    mark_columns(f);
    f.zone = directive_zone(f.tokens, f.src);
    plan_lines(f);
    mark_line_ends(f);
    array_resize(*f.operand_end, f.tokens.count);

    root: Frame;
    root.block = true;
    array_add(*f.frames, root);
    defer array_reset(*f.frames);
    defer array_reset(*f.verbatim);
    defer array_reset(*f.columns);
    defer array_reset(*f.breaks);
    defer array_reset(*f.last_on_line);
    defer array_reset(*f.layout);
    defer array_reset(*f.joined);
    defer array_reset(*f.literal_brace);
    defer array_reset(*f.operand_end);
    defer array_reset(*f.zone);

    // A byte order mark stays in front.
    if f.src.count >= 3 && f.src[0] == 0xEF && f.src[1] == 0xBB && f.src[2] == 0xBF append(*f.out, slice(f.src, 0, 3));

    for i: 0..f.tokens.count - 1 {
        tok := f.tokens[i];
        if tok.kind == .EOF break;

        if f.verbatim[i] {
            put(f, slice(f.src, tok.ws_start, tok.end - tok.ws_start));

            if tok.newlines > 0 {
                f.line_new = tok.column;
                f.line_orig = tok.column;
            }
        } else if f.breaks[i] > 0 || !f.emitted_any {
            check_joined_width(f);

            ok, message := start_line(f, i);
            if !ok return false, message;
        } else {
            put(f, spacing(f, i));
            put(f, text_of(f, i));
        }

        f.emitted_any = true;

        if !is_comment(f, i) {
            ok, message := track(f, i);
            if !ok return false, message;
            f.prev_sig = i;
            f.code_width = f.column;
        }
    }

    check_joined_width(f);

    if f.frames.count > 1 {
        top := f.frames[f.frames.count - 1];
        f.error_line, f.error_column = line_and_column(f.src, top.open_offset);
        return false, tprint("unclosed `%`", top.open);
    }

    if f.emitted_any put(f, f.newline);

    return true, "";
}

// Called as an output line ends. When a list joined onto it makes the code wider than
// `max_width`, that list (the outermost one on the line) is left as written the next time.
check_joined_width :: (f: *Formatter) {
    if f.joined_open < 0 return;

    if f.code_width > f.config.max_width {
        f.denied[f.joined_open] = true;
        f.retry = true;
    }

    f.joined_open = -1;
}

// Writes the line break(s) and indentation before token i, which starts a line.
start_line :: (f: *Formatter, i: int) -> bool, string {
    tok := f.tokens[i];

    if f.emitted_any {
        blank := min(cast(int) f.breaks[i] - 1, f.config.max_blank_lines);
        for 0..blank put(f, f.newline);
    }

    indent, ok, message := line_indent(f, i);
    if !ok return false, message;
    if indent < 0 indent = 0;
    for 1..indent put(f, " ");

    if tok.kind == .BLOCK_COMMENT {
        append_block_comment(f, i, indent - f.columns[i]);
    } else {
        put(f, text_of(f, i));
    }

    f.line_new = indent;
    f.line_orig = f.columns[i];

    return true, "";
}

// Shifts the continuation lines of a block comment along with its first line.
append_block_comment :: (f: *Formatter, i: int, delta: int) {
    text := text_of(f, i);
    lines := split(text, "\n");

    if delta < 0 {
        // Only dedent when every continuation line has the room.
        for 1..lines.count - 1 {
            line := lines[it];
            if !trim(line).count continue;

            spaces := 0;
            while spaces < line.count && line[spaces] == #char " " spaces += 1;

            if spaces < -delta {
                delta = 0;
                break;
            }
        }
    }

    for line, index: lines {
        line := line;
        // Every line of the comment ends with the file's newline: drop a `\r` of its own.
        line = trim_right(line);

        if index > 0 {
            put(f, f.newline);

            if line.count {
                if delta > 0 {
                    for 1..delta put(f, " ");
                } else if delta < 0 {
                    line = slice(line, -delta, line.count + delta);
                }
            }
        }

        put(f, line);
    }
}

relative :: inline (base_new: int, base_orig: int, column: int) -> int {
    return max(0, base_new + column - base_orig);
}

// A continuation line inside `(`, `[` or a one-line `{`: aligned after the opener, it stays
// aligned with it; otherwise it keeps its offset from the line that holds the opener. In a list
// with a trailing comma it keeps its offset from the item's first line.
continuation_indent :: (f: *Formatter, frame: *Frame, i: int) -> int {
    column := f.columns[i];
    if frame.has_item return max(frame.item_new, relative(frame.item_new, frame.item_orig, column));
    if column > frame.open_orig return frame.open_new + column - frame.open_orig;
    return relative(frame.line_new, frame.line_orig, column);
}

line_indent :: (f: *Formatter, i: int) -> indent: int, ok: bool, message: string {
    tok := f.tokens[i];
    top := *f.frames[f.frames.count - 1];

    // The items of a list with a trailing comma are one level in from the line holding its opener,
    // and its closing bracket is level with that line.
    if i < f.layout.count && f.layout[i] != .NONE && f.frames.count > 1 {
        if f.layout[i] == .CLOSER return ifx top.block then top.base else top.line_new, true, "";

        indent := ifx top.block then top.content else top.line_new + f.config.indent_width;

        // Lines that continue the item keep their offset from its first line.
        if top.block {
            top.stmt_new = indent;
            top.stmt_orig = f.columns[i];
        } else {
            top.item_new = indent;
            top.item_orig = f.columns[i];
            top.has_item = true;
        }

        return indent, true, "";
    }

    if tok.kind == .PUNCT {
        text := text_of(f, i);
        if text == "}" || text == ")" || text == "]" {
            if f.frames.count <= 1 || !closes(top.open, text) {
                f.error_line, f.error_column = line_and_column(f.src, tok.start);
                return 0, false, tprint("unbalanced `%`", text);
            }

            if top.block return top.base, true, "";

            return continuation_indent(f, top, i), true, "";
        }
    }

    if !top.block return continuation_indent(f, top, i), true, "";

    // A line continuing a statement keeps its offset from the statement's first line.
    if !starts_statement(f) return max(top.stmt_new, relative(top.stmt_new, top.stmt_orig, f.columns[i])), true, "";

    // The code this line is about: itself, or what a comment line precedes.
    code := i;
    while is_comment(f, code) code += 1;

    indent := top.content;

    if top.switch_block {
        if is_ident(f, code, "case") {
            indent = top.base + f.case_indent;
        } else if top.seen_case || (code != i && is_punct(f, code, "}")) {
            indent = top.base + f.case_indent + ifx top.seen_case then f.case_body_indent else 0;
        }
    }

    // A statement may start behind a comment on its line.
    starts_here := true;
    for i + 1..code if f.breaks[it] > 0 starts_here = false;

    if starts_here {
        top.stmt_new = indent;
        top.stmt_orig = f.columns[i];
    }

    return indent, true, "";
}

closes :: (open: string, close: string) -> bool {
    if close == "}" return open == "{" || open == ".{";
    if close == ")" return open == "(";
    if close == "]" return open == "[" || open == ".[";
    return false;
}

// Does the next code token begin a statement (rather than continue the previous line's)?
starts_statement :: (f: *Formatter) -> bool {
    p := f.prev_sig;
    if p < 0 return true;

    t := f.tokens[p];
    if t.kind == .PUNCT {
        text := text_of(f, p);
        return text == ";" || text == "{" || text == "}" || text == ".{";
    }

    if t.kind == .DIRECTIVE {
        name := directive_name(f, p);
        return name == "scope_file" || name == "scope_export" || name == "scope_module";
    }

    if t.kind == .NOTE {
        // `} @Note` / `x: int; @Note` end a declaration.
        q := p;
        while q >= 0 && (f.tokens[q].kind == .NOTE || is_comment(f, q)) q -= 1;
        return q < 0 || is_punct(f, q, "}") || is_punct(f, q, ";");
    }

    return false;
}

// Updates brackets, statement state and the operand classification after emitting token i.
track :: (f: *Formatter, i: int) -> bool, string {
    tok := f.tokens[i];

    f.operand_end[i] = classify(f, i);
    top := *f.frames[f.frames.count - 1];

    if tok.kind == .IDENT {
        // A flag reads like the word it is attached to: `-` after `return,invoker` is a prefix.
        if i >= 2 && is_punct(f, i - 1, ",") && is_flag_comma(f, i - 1) f.operand_end[i] = f.operand_end[i - 2];

        text := text_of(f, i);
        if text == "operator" f.operator_decl = true;
        if text == "case" && top.switch_block top.seen_case = true;

        return true, "";
    }

    if tok.kind != .PUNCT return true, "";

    text := text_of(f, i);
    if text == "::" f.operator_decl = false;
    if text == ":" top.colons += 1;
    if text == ";" || text == "," || text == "->" top.colons = 0;

    if is_opener(text) {
        if i < f.joined.count && f.joined[i] && f.joined_open < 0 f.joined_open = i;

        frame: Frame;
        frame.open_offset = tok.start;
        frame.open = ifx text == "{" && i < f.literal_brace.count && f.literal_brace[i] then ".{" else text;
        frame.line_new = f.line_new;
        frame.line_orig = f.line_orig;
        frame.open_new = f.column - text.count;
        frame.open_orig = f.columns[i];

        if (text == "{" || text == ".{") && f.last_on_line[i] {
            frame.block = true;
            // A header continued over several lines still indents its body by one level.
            frame.base = ifx top.block then top.stmt_new else f.line_new;
            frame.switch_block = text == "{" && opens_switch(f, i);
            frame.content = frame.base + ifx frame.switch_block then f.case_indent else f.config.indent_width;
            frame.stmt_new = frame.content;
            frame.stmt_orig = 0;
        }

        if text == "{" top.colons = 0;

        if text == "(" {
            frame.is_cast = is_cast_paren(f, i);
        }
        if text == "[" {
            frame.is_index = f.prev_sig >= 0 && f.operand_end[f.prev_sig] == .OPERAND && f.breaks[i] == 0;
        }

        array_add(*f.frames, frame);

        return true, "";
    }

    if text == "}" || text == ")" || text == "]" {
        if f.frames.count <= 1 || !closes(f.frames[f.frames.count - 1].open, text) {
            f.error_line, f.error_column = line_and_column(f.src, tok.start);
            return false, tprint("unbalanced `%`", text);
        }

        frame := pop(*f.frames);
        if text == ")" f.operand_end[i] = ifx frame.is_cast then Context_Kind.OPERATOR else .OPERAND;
        if text == "]" f.operand_end[i] = ifx frame.is_index || frame.open == ".[" then Context_Kind.OPERAND else .OPERATOR;

        if text == "}" {
            // A struct literal is a value; after a block a new statement begins.
            f.operand_end[i] = ifx frame.open == ".{" then Context_Kind.OPERAND else .OPERATOR;
            if frame.open == "{" f.frames[f.frames.count - 1].colons = 0;
        }
    }

    return true, "";
}

opens_switch :: (f: *Formatter, i: int) -> bool {
    p := f.prev_sig;
    if p >= 0 && f.tokens[p].kind == .DIRECTIVE && directive_name(f, p) == "complete" p = previous_code(f, p);
    return is_punct(f, p, "==");
}

previous_code :: (f: *Formatter, i: int) -> int {
    j := i - 1;
    while j >= 0 && is_comment(f, j) j -= 1;
    return j;
}

// No whitespace between token i and the one before it.
is_tight :: inline (f: *Formatter, i: int) -> bool {
    return f.tokens[i].ws_start == f.tokens[i].start;
}

// `cast(T)` and `cast,no_check(T)`: the parenthesized type is not an operand. The flags' commas
// count however the source spaced them (`cast, no_check(T)`), since the output writes them tight.
is_cast_paren :: (f: *Formatter, i: int) -> bool {
    p := f.prev_sig;
    while !is_ident(f, p, "cast") {
        if p < 2 || f.tokens[p].kind != .IDENT || !is_punct(f, p - 1, ",") || !is_flag_comma(f, p - 1) return false;
        p -= 2;
    }

    return true;
}

classify :: (f: *Formatter, i: int) -> Context_Kind {
    t := f.tokens[i];
    if t.kind == {
        case .IDENT;
            if one_of(text_of(f, i), KEYWORDS_BEFORE_OPERAND) return .OPERATOR;

            return .OPERAND;
        case .NUMBER; #through;
        case .STRING; #through;
        case .HERE_STRING;
            return .OPERAND;
        case .DIRECTIVE;
            if one_of(directive_name(f, i), OPERAND_DIRECTIVES) return .OPERAND;

            return .OPERATOR;
        case .PUNCT;
            text := text_of(f, i);
            if text == ".*" || text == "---" || text == ")" || text == "]" || text == "}" return .OPERAND; // refined by `track`

            return .OPERATOR;
        case; // Other members deliberately do nothing.
    }

    return .UNKNOWN;
}

context_before :: (f: *Formatter, i: int) -> Context_Kind {
    p := previous_code(f, i);
    if p < 0 return .OPERATOR;
    return f.operand_end[p];
}

// A comma that attaches a flag to a keyword: `cast,no_check`, `xx,force`, `using,except(x)`,
// `return,invoker`, `defer,scope(s)`, `push_context,defer_pop(s)`. Such a comma is written tight
// whatever spacing the source had: after one of these keywords a comma can only start a flag.
// `>>,logical` and `>>=,logical` attach their flag to an operator.
// (Directive flags never get here: they are handled by `directive_zone`.)
is_flag_comma :: (f: *Formatter, comma: int) -> bool {
    next := comma + 1;
    if f.tokens[next].kind != .IDENT return false;
    if is_shift_flag(f, comma - 1, next) return true;

    // Back over earlier flags (`cast,no_check,trunc`) to the keyword they belong to.
    p := comma - 1;
    while p >= 2 && f.tokens[p].kind == .IDENT && !is_flag_keyword(f, p) && is_punct(f, p - 1, ",") p -= 2;

    return p >= 0 && f.tokens[p].kind == .IDENT && is_flag_keyword(f, p);
}

// Whether the token `flag` changes the shift `op`: `a >>,logical 1`, `a <<=,small 1`.
is_shift_flag :: (f: *Formatter, op: int, flag: int) -> bool {
    if op < 0 || flag < 0 return false;
    right := is_punct(f, op, ">>") || is_punct(f, op, ">>=");
    if right && is_ident(f, flag, "logical") return true;

    return (right || is_punct(f, op, "<<") || is_punct(f, op, "<<=")) && is_ident(f, flag, "small");
}

is_flag_keyword :: (f: *Formatter, i: int) -> bool {
    return one_of(text_of(f, i), string.["cast", "xx", "using", "return", "defer", "push_context"]);
}

// `$T/Interface`: the `/` of a polymorphic constraint is written tight.
is_constraint_slash :: (f: *Formatter, slash: int) -> bool {
    return slash >= 2 && f.tokens[slash - 1].kind == .IDENT && (is_punct(f, slash - 2, "$") || is_punct(f, slash - 2, "$$"));
}

// NONE and SPACE are the canonical choices; PRESENCE keeps whether the source had any
// whitespace there (one space if it did), for spots where the parser looks at adjacency.
Spacing :: enum u8 {
    NONE;
    SPACE;
    PRESENCE;
}

// The whitespace to write between token i and the token before it on the same line.
spacing :: (f: *Formatter, i: int) -> string {
    rule := spacing_rule(f, i);
    if rule == .PRESENCE rule = ifx is_tight(f, i) then Spacing.NONE else .SPACE;
    if rule == .NONE && would_merge(f, i - 1, i) rule = .SPACE;
    return ifx rule == .SPACE then " " else "";
}

spacing_rule :: (f: *Formatter, i: int) -> Spacing {
    p := i - 1;
    pt := f.tokens[p];
    nt := f.tokens[i];
    ptext := ifx pt.kind == .PUNCT then text_of(f, p) else "";
    ntext := ifx nt.kind == .PUNCT then text_of(f, i) else "";

    if nt.kind == .LINE_COMMENT return .SPACE;

    if nt.kind == .BLOCK_COMMENT || pt.kind == .BLOCK_COMMENT {
        if ptext == "(" || ptext == "[" || ptext == ".[" return .NONE;
        if ntext == ")" || ntext == "]" || ntext == "," || ntext == ";" return .NONE;
        return .SPACE;
    }

    if f.operator_decl || adjacency_matters(f.zone, f.tokens, f.src, p, i) return .PRESENCE;

    // Separators and brackets. A trailing comma before `,,` stands apart from it:
    // `f(a, b, ,, allocator = temp)`.
    if ntext == "," && ptext == "," && i + 1 < f.tokens.count && is_punct(f, i + 1, ",") return .SPACE;
    if ntext == "," || ntext == ";" return .NONE;

    if ptext == "," {
        if is_flag_comma(f, p) || ntext == ")" || ntext == "]" return .NONE;
        return .SPACE;
    }

    if ptext == ";" return .SPACE;
    if ptext == "(" || ptext == "[" || ptext == ".[" return .NONE;
    if ntext == ")" || ntext == "]" return .NONE;
    if ptext == "{" || ptext == ".{" return ifx ntext == "}" then .NONE else .SPACE;
    if ntext == "{" || ntext == "}" return .SPACE;

    // `x: int`, `N: int : 5`.
    if ntext == ":" return ifx f.frames[f.frames.count - 1].colons > 0 then Spacing.SPACE else .NONE;
    if ptext == ":" return .SPACE;

    if one_of(ntext, SPACED_OPERATORS) || one_of(ptext, SPACED_OPERATORS) return .SPACE;

    before := context_before(f, i);

    if ntext == ".*" return .NONE;
    if ntext == "." || ntext == ".{" || ntext == ".[" || ntext == ".." return ifx before == .OPERAND then Spacing.NONE else .SPACE;
    if ptext == "." || ptext == ".." return .NONE;
    if ptext == "$" || ptext == "$$" || ptext == "`" || ptext == "!" || ptext == "~" return .NONE;

    if (ntext == "/" && is_constraint_slash(f, i)) || (ptext == "/" && is_constraint_slash(f, p)) return .NONE;
    if one_of(ntext, BINARY_OPERATORS) || one_of(ptext, BINARY_OPERATORS) return .SPACE;

    if one_of(ntext, AMBIGUOUS_OPERATORS) {
        if before == .UNKNOWN return .PRESENCE;
        if before == .OPERAND return .SPACE;
        // A prefix operator right after another one attaches to it (`**T`, `-*p`).
        if one_of(ptext, AMBIGUOUS_OPERATORS) && context_before(f, p) == .OPERATOR && ptext != "<" && ptext != ">" return .NONE;

        return .SPACE;
    }

    if one_of(ptext, AMBIGUOUS_OPERATORS) {
        side := context_before(f, p);
        if side == .UNKNOWN return .PRESENCE;
        if side == .OPERAND || ptext == "<" || ptext == ">" return .SPACE;
        return .NONE;
    }

    if ntext == "(" || ntext == "[" {
        if pt.kind == .IDENT return ifx one_of(text_of(f, p), KEYWORDS_BEFORE_PAREN) then Spacing.SPACE else .NONE;
        if ptext == "]" && ntext == "[" return .NONE;
        if before == .OPERAND return .NONE;
        return .SPACE;
    }

    return .SPACE;
}

// Would writing tokens p and i with nothing between them lex differently?
would_merge :: (f: *Formatter, p: int, i: int) -> bool {
    pt := f.tokens[p];
    nt := f.tokens[i];
    a := text_of(f, p);
    b := text_of(f, i);

    if !a.count || !b.count return false;
    if is_ident_char(a[a.count - 1]) && (is_ident_char(b[0]) || b[0] == #char "\\") return true;
    // A note runs to the next whitespace, so whatever follows it stays apart, except a closing
    // bracket, which ends the note's text. A `,` or `;` written after a space stays after it.
    if pt.kind == .NOTE return !(nt.kind == .PUNCT && one_of(b, string.[")", "]", "}"]));
    if pt.kind == .NUMBER && b[0] == #char "." && !begins_with(b, "..") return true;
    // `1.2.3` is `1.2`, `.`, `3`; once the rule above spaces `1.2 .`, a tight `.3` would lex as a
    // float, so the digits after a lone `.` get a space too.
    if pt.kind == .PUNCT && a == "." && nt.kind == .NUMBER && is_digit(b[0]) return true;
    // `.. .5`: without the space the three points would be read as `..` and `.`.
    if pt.kind == .PUNCT && a[a.count - 1] == #char "." && nt.kind == .NUMBER && b[0] == #char "." return true;
    if a[a.count - 1] == #char "/" && (b[0] == #char "/" || b[0] == #char "*") return true;

    if pt.kind == .PUNCT && nt.kind == .PUNCT {
        for PUNCTUATION {
            if it.count > a.count && begins_with(it, a) && it[a.count] == b[0] return true;
        }
    }

    return false;
}

// Doc examples: the ```jai blocks inside runs of `//` comment lines are formatted as Jai of
// their own. A block is left as written when it is marked `ignore` or `compile_fail`, sits in a
// `// jaifmt: off` region or holds `// jaifmt: off` itself, does not format, or would not format
// to itself a second time.

// The text before the first line break at or after `pos` (without a carriage return), and where
// the next line starts.
take_line :: (text: string, pos: s64) -> line: string, next: s64 {
    end := pos;
    while end < text.count && text[end] != #char "\n" end += 1;

    next := end;
    if next < text.count next += 1;

    if end > pos && text[end - 1] == #char "\r" end -= 1;

    return slice(text, pos, end - pos), next;
}

// For a line that starts with `//` after some spaces: the number of spaces and where the comment's
// text begins (after one optional space).
comment_prefix :: (line: string) -> indent: int, start: int, ok: bool {
    n := 0;
    while n < line.count && line[n] == #char " " n += 1;

    if n + 1 >= line.count || line[n] != #char "/" || line[n + 1] != #char "/" return 0, 0, false;

    start := n + 2;
    if start < line.count && line[start] == #char " " start += 1;

    return n, start, true;
}

// The next word of a fence's info string, which is split at commas and spaces outside
// parentheses (`jai,only(linux, macos) no_run`).
next_fence_word :: (info: string, pos: *int) -> string, bool {
    i := pos.*;

    while i < info.count && (info[i] == #char "," || is_blank(info[i])) i += 1;

    if i >= info.count {
        pos.* = i;
        return "", false;
    }

    from := i;
    depth := 0;

    while i < info.count {
        c := info[i];

        if c == #char "(" depth += 1;
        if c == #char ")" && depth > 0 depth -= 1;
        if depth == 0 && (c == #char "," || is_blank(c)) break;

        i += 1;
    }

    pos.* = i;

    return slice(info, from, i - from), true;
}

// Whether the fence info string `info` opens a block that gets formatted.
formats_fence :: (info: string) -> bool {
    pos := 0;
    first, found := next_fence_word(info, *pos);

    if !found || first != "jai" return false;

    while true {
        word, more := next_fence_word(info, *pos);
        if !more break;
        if word == "ignore" || word == "compile_fail" return false;
    }

    return true;
}

is_word_char :: inline (c: u8) -> bool {
    return c == #char "_" || (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || (c >= #char "0" && c <= #char "9");
}

// Whether `code` declares `main` at its top level (the doc tests run such a block as it is).
declares_main :: (code: string) -> bool {
    pos := 0;

    while pos < code.count {
        line, next := take_line(code, pos);

        pos = next;

        if !line.count || is_blank(line[0]) continue;

        end := 0;
        while end < line.count && is_word_char(line[end]) end += 1;

        if slice(line, 0, end) == "main" && begins_with(trim(slice(line, end, line.count - end)), "::") return true;
    }

    return false;
}

EXAMPLE_WRAPPER :: "__doc_example :: () {";

// `code` formatted as a Jai file, or, when it has no `main`, as the body of a procedure. The
// result is only returned when it keeps the tokens of `code`.
format_example_once :: (code: string, config: Format_Config) -> string, bool {
    whole := format_text(code, config);
    if !whole.ok return "", false;

    if declares_main(code) {
        if check_equivalent(code, whole.output) return whole.output, true;

        free(whole.output);
        return "", false;
    }

    free(whole.output);

    wrapped := format_text(tprint("%\n%}\n", EXAMPLE_WRAPPER, code), config);
    if !wrapped.ok return "", false;

    defer free(wrapped.output);

    text := wrapped.output;
    header, body_start := take_line(text, 0);

    if header != EXAMPLE_WRAPPER return "", false;

    // The closing brace is the last line.
    if !text.count || text[text.count - 1] != #char "\n" return "", false;

    close_start := text.count - 1;
    while close_start > 0 && text[close_start - 1] != #char "\n" close_start -= 1;

    if close_start < body_start || trim(slice(text, close_start, text.count - close_start)) != "}" return "", false;

    out: String_Builder;
    pos := body_start;

    while pos < close_start {
        line, next := take_line(text, pos);

        pos = next;

        spaces := 0;
        while spaces < line.count && line[spaces] == #char " " spaces += 1;

        strip := min(spaces, config.indent_width);

        append(*out, slice(line, strip, line.count - strip));
        append(*out, "\n");
    }

    candidate := builder_to_string(*out);

    free_buffers(*out);

    if check_equivalent(code, candidate) return candidate, true;

    free(candidate);

    return "", false;
}

// The formatted `code`, when formatting it is safe: it formats, and formatting the result gives
// the result back.
format_example :: (code: string, config: Format_Config) -> string, bool {
    first, ok := format_example_once(code, config);
    if !ok return "", false;

    second, again_ok := format_example_once(first, config);

    if !again_ok {
        free(first);
        return "", false;
    }

    defer free(second);

    if second != first {
        free(first);
        return "", false;
    }

    return first, true;
}

// The comment lines from `from` to `to` in `text` (the body of one block) formatted and written
// out as comment lines again. `indent` is the comment's indentation and `fence_indent` the
// spaces the fence itself is indented by inside the comment.
format_doc_block :: (text: string, from: s64, to: s64, indent: int, fence_indent: int, config: Format_Config, newline: string) -> string, bool {
    code_builder: String_Builder;

    defer free_buffers(*code_builder);

    pos := from;
    blank := true;

    while pos < to {
        line, next := take_line(text, pos);

        pos = next;

        line_indent, start, is_comment := comment_prefix(line);
        if !is_comment || line_indent != indent return "", false;

        // Only `// ` or a bare `//` begin a line of text, so the prefix can be written back.
        if start != line_indent + 3 && start != line.count return "", false;

        content := slice(line, start, line.count - start);

        if content.count {
            if !trim(content).count || trim(content) == "// jaifmt: off" return "", false;

            spaces := 0;
            while spaces < content.count && content[spaces] == #char " " spaces += 1;
            if spaces < fence_indent return "", false;

            content = slice(content, fence_indent, content.count - fence_indent);
            blank = false;
        }

        append(*code_builder, content);
        append(*code_builder, "\n");
    }

    if blank return "", false;

    code := builder_to_string(*code_builder);

    defer free(code);

    inner := doc_example_config(config);
    inner.format_doc_examples = false;
    inner.max_width = max(inner.max_width - indent - 3 - fence_indent, 10);

    formatted, ok := format_example(code, inner);
    if !ok return "", false;

    defer free(formatted);

    if formatted == code return "", false;

    out: String_Builder;

    pos = 0;

    while pos < formatted.count {
        line, next := take_line(formatted, pos);

        pos = next;

        for 1..indent append(*out, " ");

        append(*out, "//");

        if line.count {
            append(*out, " ");
            for 1..fence_indent append(*out, " ");
            append(*out, line);
        }

        append(*out, newline);
    }

    result := builder_to_string(*out);

    free_buffers(*out);

    return result, true;
}

// `text` with the doc examples in its comments formatted, and whether any changed.
format_doc_examples_in :: (text: string, config: Format_Config, newline: string) -> string, bool {
    out: String_Builder;

    defer free_buffers(*out);

    changed := false;
    off := false;
    pos := 0;

    while pos < text.count {
        line, next := take_line(text, pos);

        append(*out, slice(text, pos, next - pos));
        pos = next;

        indent, start, is_comment := comment_prefix(line);
        if !is_comment continue;

        content := slice(line, start, line.count - start);

        if trim(content) == "jaifmt: off" off = true;
        if trim(content) == "jaifmt: on" off = false;
        if off continue;

        fence_indent := 0;
        while fence_indent < content.count && content[fence_indent] == #char " " fence_indent += 1;

        fence := slice(content, fence_indent, content.count - fence_indent);
        if !begins_with(fence, "```") || !formats_fence(slice(fence, 3, fence.count - 3)) continue;

        // The block ends at the next line of the same comment that is only a fence.
        scan := pos;
        closed := false;

        while scan < text.count {
            inner, after := take_line(text, scan);
            inner_indent, inner_start, inner_comment := comment_prefix(inner);

            if !inner_comment || inner_indent != indent break;

            if trim(slice(inner, inner_start, inner.count - inner_start)) == "```" {
                closed = true;
                break;
            }

            scan = after;
        }

        if !closed continue;

        body, ok := format_doc_block(text, pos, scan, indent, fence_indent, config, newline);

        if ok {
            append(*out, body);
            free(body);
            changed = true;
        } else {
            append(*out, slice(text, pos, scan - pos));
        }

        pos = scan;
    }

    return builder_to_string(*out), changed;
}

// Whether `before` and `after` have the same tokens once their line comments are left out. The
// doc example pass changes the number of comment lines, and must not touch anything else.
same_code_tokens :: (before: string, after: string) -> bool {
    a := lex(before);

    defer array_free(a.tokens);

    b := lex(after);

    defer array_free(b.tokens);

    if a.error.count || b.error.count return false;

    ia := 0;
    ib := 0;

    while true {
        while a.tokens[ia].kind == .LINE_COMMENT ia += 1;
        while b.tokens[ib].kind == .LINE_COMMENT ib += 1;

        ta := a.tokens[ia];
        tb := b.tokens[ib];

        if ta.kind != tb.kind || token_text(before, ta) != token_text(after, tb) return false;
        if ta.kind == .EOF return true;

        ia += 1;
        ib += 1;
    }

    return false;
}
