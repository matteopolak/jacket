// Procedure headers, read from tokens, to know where a return list ends.
//
// In a list, the comma in `(cb: (int) -> int, x: int)` separates parameters and the one in
// `.{ run = (x: int) -> bool, string { ... } }` separates return values. This follows the rule of
// jaic's parser (`parse_returns` in crates/jaic-syntax/src/parser/procedure.rs):
//
// - `-> ( ... )` not followed by `->` is a return list in parentheses, and ends at its `)`.
// - Otherwise one return value follows, and a comma adds another one. In an argument, parameter
//   or literal list it does so only when the text from the comma to the next `,` `;` or closing
//   bracket reaches a `{`. Outside such a list every comma does.
//
// Anything it cannot read gives -1, and the list is then left as written.
// crates/jaic-cli/tests/native/formatter_headers.rs compares it with jaic's parser.

#scope_module

// Where the return list of an arrow ends, for the comparison with the compiler's parser: the
// byte offset of the `->` and the offset just past the last return value, both -1 when unknown.
Return_List_End :: struct {
    arrow: s64;
    end: s64;
}

return_list_ends :: (src: string) -> [..] Return_List_End {
    ends: [..] Return_List_End;
    lexed := lex(src);

    defer array_free(lexed.tokens);

    if lexed.error.count return ends;

    f: Formatter;
    f.src = src;
    f.tokens = lexed.tokens;

    n := f.tokens.count;
    partner: [..] int;
    enclosing: [..] int;
    open: [..] int;

    defer array_free(partner);
    defer array_free(enclosing);
    defer array_free(open);
    defer array_free(f.literal_brace);
    array_resize(*partner, n);
    array_resize(*enclosing, n);
    array_resize(*f.literal_brace, n);

    for i: 0..n - 1 {
        partner[i] = -1;
        enclosing[i] = ifx open.count then open[open.count - 1] else -1;

        if f.tokens[i].kind != .PUNCT continue;

        text := text_of(*f, i);
        if is_opener(text) {
            array_add(*open, i);
        } else if text == "}" || text == ")" || text == "]" {
            if !open.count || !closes(text_of(*f, open[open.count - 1]), text) return ends;

            o := pop(*open);
            partner[o] = i;
            partner[i] = o;
        }
    }

    if open.count return ends;

    for o: 0..n - 1 {
        if is_punct(*f, o, "{") && partner[o] > o f.literal_brace[o] = opens_dotless_literal(*f, o, partner[o], enclosing);
    }

    headers: Headers;
    headers.f = *f;
    headers.partner = partner;
    headers.enclosing = enclosing;

    for i: 0..n - 1 {
        if !is_punct(*f, i, "->") continue;

        region, value_end := return_list_end(*headers, i, in_list(*headers, enclosing[i]), 0);

        // `-> ()` returns nothing.
        if region >= 0 && value_end < 0 continue;

        found: Return_List_End;
        found.arrow = f.tokens[i].start;
        found.end = ifx region < 0 then -1 else f.tokens[value_end].end;
        array_add(*ends, found);
    }

    return ends;
}

Headers :: struct {
    f: *Formatter;
    partner: [] int;
    enclosing: [] int;
}

// Whether the tokens directly inside the bracket at `o` (-1: none) are in an argument, parameter
// or literal list, where a comma separates items. Brackets that only group (parentheses around a
// type or a return list, an array size) are as the list around them is.
in_list :: (h: *Headers, o: int) -> bool {
    f := h.f;

    while o >= 0 {
        text := text_of(f, o);

        if text == ".{" || text == ".[" return true;
        if text == "{" return f.literal_brace[o];
        if text == "[" && is_array_literal(h, o) return true;

        if text == "(" {
            p := previous_code(f, o);
            returns := p >= 0 && is_punct(f, p, "->") && is_return_parens(h, o);

            if !returns && (starts_header(h, o) || is_call(h, o) || follows_type_directive(f, p)) return true;
        }

        o = h.enclosing[o];
    }

    return false;
}

// The last token of the return list after the `->` at `arrow`: `region` includes the `)` of a
// list in parentheses, `value` is the last token of the last return value (-1 for `-> ()`).
// `region` is -1 when the list cannot be read.
return_list_end :: (h: *Headers, arrow: int, listed: bool, depth: int) -> region: int, value: int {
    f := h.f;

    if depth > MAX_NESTING return -1, -1;

    i := next_code(f, arrow);
    region := -1;
    value := -1;

    if is_punct(f, i, "(") && is_return_parens(h, i) {
        close := h.partner[i];
        j := next_code(f, i);

        while j < close {
            value = return_value(h, j, listed, depth + 1);
            if value < 0 return -1, -1;

            j = next_code(f, value);
            if !is_punct(f, j, ",") && !is_punct(f, j, ";") break;

            j = next_code(f, j);
        }

        if j != close return -1, -1;

        region = close;
    } else {
        value = return_value(h, i, listed, depth + 1);

        while value >= 0 {
            comma := next_code(f, value);
            if !is_punct(f, comma, ",") break;
            if listed && !precedes_body(h, comma) break;

            value = return_value(h, next_code(f, comma), listed, depth + 1);
        }

        region = value;
    }

    if region < 0 || !can_follow_header(f, next_code(f, region)) return -1, -1;

    return region, value;
}

#scope_file

PROC_FLAGS :: string.[
    "c_call", "no_context", "expand", "compiler", "intrinsic", "elsewhere", "foreign", "symmetric",
    "cpp_method", "cpp_return_type_is_non_pod", "runtime_support", "no_debug", "no_abc", "no_aoc",
    "deprecated", "program_export", "modify", "type_info_none", "no_call",
];

// Flags that also mark other things, so one after `( ... )` does not show a header.
OTHER_PROC_FLAGS :: string.["dump", "entry_point", "no_alias", "compile_time", "target_features"];

CAST_FLAGS :: string.["no_check", "trunc", "force"];

BINARY_OPERATORS :: string.[
    "||", "&&", "==", "!=", "<", "<=", ">", ">=", "+", "-", "%", "*", "/", "&", "|", "^", "<<",
    ">>", "<<<", ">>>",
];

PREFIX_OPERATORS :: string.["-", "+", "!", "~", "*", "<<", "`", "$", "$$"];

next_code :: (f: *Formatter, i: int) -> int {
    j := i + 1;
    while j < f.tokens.count - 1 && is_comment(f, j) j += 1;
    return min(j, f.tokens.count - 1);
}

is_name :: inline (f: *Formatter, i: int) -> bool {
    return f.tokens[i].kind == .IDENT;
}

is_string :: inline (f: *Formatter, i: int) -> bool {
    return f.tokens[i].kind == .STRING || f.tokens[i].kind == .HERE_STRING;
}

is_end :: inline (f: *Formatter, i: int) -> bool {
    return f.tokens[i].kind == .EOF;
}

is_directive :: (f: *Formatter, i: int, name: string) -> bool {
    return f.tokens[i].kind == .DIRECTIVE && directive_name(f, i) == name;
}

can_follow_header :: (f: *Formatter, i: int) -> bool {
    t := f.tokens[i];
    if t.kind == .EOF || t.kind == .DIRECTIVE || t.kind == .NOTE return true;

    text := text_of(f, i);
    if t.kind == .IDENT return text == "inline" || text == "no_inline";

    return one_of(text, string.[",", ";", ")", "]", "}", "{", "="]);
}

// Whether the `(` at `o` in return position holds return values, not parameters.
is_return_parens :: (h: *Headers, o: int) -> bool {
    return !is_punct(h.f, next_code(h.f, h.partner[o]), "->");
}

// jaic's `paren_starts_header`: parameters, not an expression in parentheses.
starts_header :: (h: *Headers, o: int) -> bool {
    f := h.f;
    close := h.partner[o];
    after := next_code(f, close);

    if is_punct(f, after, "->") || is_punct(f, after, "=>") return true;
    if f.tokens[after].kind == .DIRECTIVE && one_of(directive_name(f, after), PROC_FLAGS) return true;

    first := next_code(f, o);
    if first == close return true;

    if is_punct(f, first, "$") || is_punct(f, first, "$$") || is_punct(f, first, "..") return true;
    if is_directive(f, first, "discard") return true;

    second := next_code(f, first);

    if is_name(f, first) {
        if is_ident(f, first, "using") && is_name(f, second) return true;
        if is_ident(f, first, "cast") return false;
        if second < close && (is_punct(f, second, ":") || is_punct(f, second, ":=") || is_punct(f, second, "::") || is_punct(f, second, ",")) return true;
    }

    if f.tokens[first].kind == .DIRECTIVE return false;

    depth := 0;

    for i: first..close - 1 {
        if f.tokens[i].kind != .PUNCT continue;

        text := text_of(f, i);
        if is_opener(text) {
            depth += 1;
        } else if text == ")" || text == "]" || text == "}" {
            depth -= 1;
        } else if text == "," && depth == 0 && !is_cast_comma(f, i) {
            return true;
        }
    }

    return false;
}

// The comma of `cast,no_check` or `xx,trunc`, which separates nothing.
is_cast_comma :: (f: *Formatter, comma: int) -> bool {
    before := previous_code(f, comma);
    after := next_code(f, comma);

    if before >= 0 && (is_punct(f, before, ">>") || is_punct(f, before, ">>=")) return is_ident(f, after, "logical");
    if before < 0 || !is_name(f, before) || !is_name(f, after) return false;

    word := text_of(f, before);

    return (word == "cast" || word == "xx" || one_of(word, CAST_FLAGS)) && one_of(text_of(f, after), CAST_FLAGS);
}

// Whether the `(` at `o` holds the arguments of the value before it.
is_call :: (h: *Headers, o: int) -> bool {
    f := h.f;
    p := previous_code(f, o);

    if p < 0 return false;

    if is_name(f, p) return !one_of(text_of(f, p), KEYWORDS_BEFORE_OPERAND);
    if is_punct(f, p, ")") return !is_ident(f, previous_code(f, h.partner[p]), "cast");

    return is_punct(f, p, "]") || is_punct(f, p, ".*") || is_punct(f, p, "}");
}

// `#type (` and `#type,distinct (`.
follows_type_directive :: (f: *Formatter, p: int) -> bool {
    while p >= 2 && is_name(f, p) && is_punct(f, previous_code(f, p), ",") p = previous_code(f, previous_code(f, p));
    return p >= 0 && is_directive(f, p, "type");
}

// jaic's `bracket_is_literal`, for the `[` at `o`: `[1, 2]` rather than `[2] int`.
is_array_literal :: (h: *Headers, o: int) -> bool {
    f := h.f;
    first := next_code(f, o);

    if is_punct(f, first, "..") && next_code(f, first) == h.partner[o] return false;

    after := next_code(f, h.partner[o]);

    if is_name(f, after) return one_of(text_of(f, after), string.["then", "else", "if", "for", "while", "case", "ifx", "using"]);
    if f.tokens[after].kind == .DIRECTIVE return false;

    for text: string.["*", "(", "$", "$$", ".."] if is_punct(f, after, text) return false;

    if is_punct(f, after, "[") {
        for i: o + 1..h.partner[o] - 1 if h.enclosing[i] == o && is_punct(f, i, ",") return true;
        return false;
    }

    return true;
}

// jaic's `return_list_precedes_body`: the text from the comma to the next separator of the list
// reaches a `{`, so it is another return value of a procedure whose body follows.
precedes_body :: (h: *Headers, comma: int) -> bool {
    f := h.f;
    depth := 0;

    for i: comma + 1..f.tokens.count - 1 {
        if f.tokens[i].kind != .PUNCT continue;

        text := text_of(f, i);

        if text == "(" || text == "[" {
            depth += 1;
        } else if (text == ")" || text == "]") && depth > 0 {
            depth -= 1;
        } else if depth == 0 {
            if text == "{" return true;
            if text == "," || text == ";" || text == ")" || text == "}" || text == "]" return false;
        }
    }

    return false;
}

// `name: T = value`, `name := value` (also written `: =`) or `T`, then `#must`. Gives the value's last token.
return_value :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;
    last := -1;
    colon := next_code(f, i);

    if is_name(f, i) && is_punct(f, colon, ":=") {
        last = expression(h, next_code(f, colon), listed, depth);
    } else if is_name(f, i) && is_punct(f, colon, ":") && is_punct(f, next_code(f, colon), "=") {
        // `: =`, the same as `:=`.
        last = expression(h, next_code(f, next_code(f, colon)), listed, depth);
    } else if is_name(f, i) && is_punct(f, colon, ":") {
        last = expression(h, next_code(f, colon), listed, depth);

        // Only a named return value takes a default.
        if last >= 0 {
            assign := next_code(f, last);
            if is_punct(f, assign, "=") last = expression(h, next_code(f, assign), listed, depth);
        }
    } else {
        last = expression(h, i, listed, depth);
    }

    if last < 0 return -1;

    must := next_code(f, last);

    return ifx is_directive(f, must, "must") then must else last;
}

// The last token of the expression that starts at `i`: operands joined by binary operators.
expression :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;
    last := operand(h, i, listed, depth);

    while last >= 0 {
        op := next_code(f, last);
        if f.tokens[op].kind != .PUNCT || !one_of(text_of(f, op), BINARY_OPERATORS) break;
        if is_punct(f, op, "==") && is_punct(f, next_code(f, op), "{") break;

        right := next_code(f, op);
        // `$T/interface Shape`
        if is_punct(f, op, "/") && is_ident(f, right, "interface") right = next_code(f, right);

        last = operand(h, right, listed, depth);
    }

    return last;
}

operand :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;

    if depth > MAX_NESTING return -1;

    t := f.tokens[i];

    if t.kind == .NUMBER || t.kind == .STRING || t.kind == .HERE_STRING return postfix(h, i);

    if t.kind == .IDENT return word_operand(h, i, listed, depth);

    if t.kind == .DIRECTIVE return directive_operand(h, i, listed, depth);

    if t.kind != .PUNCT return -1;

    text := text_of(f, i);

    if one_of(text, PREFIX_OPERATORS) return operand(h, next_code(f, i), listed, depth + 1);
    if text == "---" return i;
    if text == "->" return procedure(h, i, listed, depth + 1);

    if text == "." {
        name := next_code(f, i);
        return ifx is_name(f, name) then postfix(h, name) else -1;
    }

    if text == ".{" || text == ".[" return postfix(h, h.partner[i]);
    if text == "{" return ifx f.literal_brace[i] then postfix(h, h.partner[i]) else -1;

    if text == "[" {
        if is_array_literal(h, i) return postfix(h, h.partner[i]);
        return operand(h, next_code(f, h.partner[i]), listed, depth + 1);
    }

    if text == "(" {
        first := next_code(f, i);

        // `(.*) value`
        if is_punct(f, first, ".*") && next_code(f, first) == h.partner[i] return operand(h, next_code(f, h.partner[i]), listed, depth + 1);
        if starts_header(h, i) return procedure(h, i, listed, depth + 1);

        return postfix(h, h.partner[i]);
    }

    return -1;
}

word_operand :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;
    word := text_of(f, i);
    next := next_code(f, i);

    if word == "ifx" return -1;

    if word == "cast" || word == "xx" {
        while is_punct(f, next, ",") && is_name(f, next_code(f, next)) next = next_code(f, next_code(f, next));

        if word == "cast" {
            if !is_punct(f, next, "(") return -1;
            next = next_code(f, h.partner[next]);
        }

        return operand(h, next, listed, depth + 1);
    }

    if word == "inline" || word == "no_inline" {
        if is_punct(f, next, "->") || (is_punct(f, next, "(") && starts_header(h, next)) return procedure(h, next, listed, depth + 1);
        return operand(h, next, listed, depth + 1);
    }

    if word == "struct" || word == "union" || word == "enum" || word == "enum_flags" {
        // To the body, past parameters, an enum's type and directives.
        while !is_punct(f, next, "{") {
            if is_end(f, next) || is_punct(f, next, ";") || is_punct(f, next, ")") || is_punct(f, next, "}") return -1;
            if is_punct(f, next, "(") next = h.partner[next];
            next = next_code(f, next);
        }

        return postfix(h, h.partner[next]);
    }

    if is_punct(f, next, "=>") return lambda_body(h, next, listed, depth);

    return postfix(h, i);
}

directive_operand :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;
    name := directive_name(f, i);

    if name == "Context" || one_of(name, OPERAND_DIRECTIVES) return postfix(h, i);

    next := next_code(f, i);
    if name == "char" return ifx is_string(f, next) then postfix(h, next) else -1;
    if name != "type" && name != "run" return -1;

    // `#type,distinct`
    while is_punct(f, next, ",") && is_name(f, next_code(f, next)) next = next_code(f, next_code(f, next));

    if name == "run" {
        if is_punct(f, next, "{") return h.partner[next];
        return operand(h, next, listed, depth + 1);
    }

    last := ifx is_punct(f, next, "(") then procedure(h, next, listed, depth + 1) else operand(h, next, listed, depth + 1);
    if last < 0 return -1;

    // `#type,isa s32 #from(s32, u32)`
    from := next_code(f, last);
    if is_directive(f, from, "from") {
        open := next_code(f, from);
        return ifx is_punct(f, open, "(") then h.partner[open] else -1;
    }

    return last;
}

// Member access, calls, subscripts and literals after a value.
postfix :: (h: *Headers, last: int) -> int {
    f := h.f;

    while true {
        next := next_code(f, last);
        if f.tokens[next].kind != .PUNCT break;

        text := text_of(f, next);

        if text == ".*" {
            last = next;
        } else if text == "." && is_name(f, next_code(f, next)) {
            last = next_code(f, next);
        } else if text == "(" || text == "[" || text == ".{" || text == ".[" {
            // `(.*)` starts a prefix dereference, not an argument list.
            if text == "(" && is_punct(f, next_code(f, next), ".*") && next_code(f, next_code(f, next)) == h.partner[next] break;

            last = h.partner[next];
        } else {
            break;
        }
    }

    return last;
}

lambda_body :: (h: *Headers, arrow: int, listed: bool, depth: int) -> int {
    body := next_code(h.f, arrow);
    if is_punct(h.f, body, "{") return h.partner[body];

    return expression(h, body, listed, depth + 1);
}

// A procedure type inside a return list, from its `(` or `->`, with its return list and flags.
// One with a body is not valid there: jaic asks for parentheses.
procedure :: (h: *Headers, i: int, listed: bool, depth: int) -> int {
    f := h.f;
    last := i;
    arrow := i;

    if is_punct(f, i, "(") {
        last = h.partner[i];
        arrow = next_code(f, last);
        if is_punct(f, arrow, "=>") return lambda_body(h, arrow, listed, depth);
    }

    if is_punct(f, arrow, "->") {
        region := return_list_end(h, arrow, listed, depth);
        if region < 0 return -1;

        last = region;
    }

    last = flags(h, last, listed, depth);
    if last < 0 || is_punct(f, next_code(f, last), "{") return -1;

    return last;
}

// The directives after a header, with their operands.
flags :: (h: *Headers, last: int, listed: bool, depth: int) -> int {
    f := h.f;

    while true {
        next := next_code(f, last);

        if is_ident(f, next, "inline") || is_ident(f, next, "no_inline") {
            last = next;
            continue;
        }

        if f.tokens[next].kind != .DIRECTIVE break;

        name := directive_name(f, next);
        if !one_of(name, PROC_FLAGS) && !one_of(name, OTHER_PROC_FLAGS) break;

        last = next;
        operand_at := next_code(f, last);

        if name == "intrinsic" || name == "compiler" || name == "target_features" || name == "deprecated" || name == "program_export" {
            if f.tokens[operand_at].kind == .STRING last = operand_at;
        } else if name == "foreign" || name == "elsewhere" {
            // `#elsewhere` takes a library only from its own line.
            same_line := name == "foreign" || !contains_newline(f.src, f.tokens[last].end, f.tokens[operand_at].start);

            if same_line && is_name(f, operand_at) {
                last = operand_at;
                operand_at = next_code(f, last);
            }

            if same_line && f.tokens[operand_at].kind == .STRING last = operand_at;
        } else if name == "modify" {
            last = ifx is_punct(f, operand_at, "{") then h.partner[operand_at] else expression(h, operand_at, listed, depth + 1);
            if last < 0 return -1;
        }
    }

    return last;
}
