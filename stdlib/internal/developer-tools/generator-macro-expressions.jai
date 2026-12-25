#scope_module
#import "Basic";
#import "String";

gme_raw_tokens :: (value: Macro_Value) -> string {
    if !gm_tokens_valid(value.tokens) return "";
    if value.tokens.count == 0 return copy_string("");

    unit := gm_token_unit();
    if !unit return "";

    builder: String_Builder;

    defer free_buffers(*builder);

    for token, index: value.tokens {
        native := clang_getTokenSpelling(unit, token);
        if index > 0 append(*builder, " ");
        append(*builder, to_string(clang_getCString(native)));
        clang_disposeString(native);
    }

    return builder_to_string(*builder);
}

gme_expect_tokens :: (tokens: [] CXToken, start: int, expected: [] string) -> bool {
    if !gm_tokens_valid(tokens) return false;

    if start < 0 {
        gm_input_error("token matching requires a nonnegative start index");
        return false;
    }

    if start > tokens.count || expected.count > tokens.count - start return false;
    if expected.count == 0 return true;

    unit := gm_token_unit();
    if !unit return false;

    for text, index: expected {
        native := clang_getTokenSpelling(unit, tokens[start + index]);
        equal := to_string(clang_getCString(native)) == text;
        clang_disposeString(native);
        if !equal return false;
    }

    return true;
}

gme_final_child :: (cur: CXCursor) -> *Expression {
    if clang_Cursor_isNull(cur) != 0 return null;

    children := native_children(cur);

    defer array_free(children);
    if children.count == 0 return null;

    expression, skip := create_expression_from_cursor(children[children.count - 1], cur);
    if skip return null;

    return expression;
}

gme_call_expression :: (cur: CXCursor, expect_type_ref: bool) -> *Expression {
    if clang_Cursor_isNull(cur) != 0 return null;

    if expect_type_ref {
        if cur.kind == .GNUNullExpr || cur.kind == .CXXNullPtrLiteralExpr return cast(*Expression) gm_native_literal(cur, clang_getNullCursor());
        if cur.kind == .UnaryExpr return cast(*Expression) gm_native_literal(cur, clang_getNullCursor());
    }

    children := native_children(cur);

    defer array_free(children);
    if children.count == 0 return null;

    first := 0;
    if children[0].kind == .TypeRef first = 1;

    if cur.kind == .CXXFunctionalCastExpr && children.count - first == 1 {
        child := children[first];
        if child.kind == .InitListExpr return gm_build_expression(child, cur);

        native := clang_getCanonicalType(clang_getCursorType(cur));
        if expect_type_ref && native.kind != .Record && native.kind != .Unexposed {
            if child.kind == .IntegerLiteral || child.kind == .FloatingLiteral || child.kind == .CharacterLiteral || child.kind == .StringLiteral || child.kind == .CXXBoolLiteralExpr return cast(*Expression) gm_native_literal(cur, clang_getNullCursor());
        }
    }

    values: [..] CXCursor;

    defer array_free(values);

    for index: first..children.count - 1 {
        child := children[index];
        if expect_type_ref && children.count - first == 1 && (child.kind == .GNUNullExpr || child.kind == .CXXNullPtrLiteralExpr || child.kind == .UnaryExpr) return cast(*Expression) gm_native_literal(child, cur);

        if child.kind == .MemberRefExpr || child.kind == .DeclRefExpr || child.kind == .CallExpr || child.kind == .LambdaExpr || child.kind == .NamespaceRef || child.kind == .TemplateRef {
            gm_construction_error("unsupported native child in constructor expression");
            return null;
        }

        if child.kind == .UnaryOperator && clang_getCursorUnaryOperatorKind(child) == .AddrOf {
            gm_construction_error("constructor expression cannot represent native address-of");
            return null;
        }

        if clang_isExpression(child.kind) == 0 {
            gm_construction_error("constructor expression requires expression children after its type reference");
            return null;
        }

        array_add(*values, child);
    }

    return gm_aggregate_expression(cur, values);
}

GME_Token :: struct {
    text: string;
    kind: CXTokenKind;
    native: CXToken;
    file: CXFile;
    start: u32;
    end: u32;
    adjacent: bool;
}

gme_token_copy :: (value: Macro_Value) -> [..] GME_Token, bool {
    result: [..] GME_Token;
    if !gm_tokens_valid(value.tokens) return result, false;
    if value.tokens.count == 0 return result, true;

    unit := gm_token_unit();
    if !unit return result, false;

    for token: value.tokens {
        if clang_getTokenKind(token) == .Comment {
            file: CXFile;
            clang_getSpellingLocation(clang_getTokenLocation(unit, token), *file, null, null, null);
            if gm_comments_left_out(file) continue;
        }

        native := clang_getTokenSpelling(unit, token);
        item: GME_Token;
        item.text = copy_string(to_string(clang_getCString(native)));
        clang_disposeString(native);
        item.kind = clang_getTokenKind(token);
        item.native = token;
        range := clang_getTokenExtent(unit, token);
        end_file: CXFile;

        clang_getSpellingLocation(clang_getRangeStart(range), *item.file, null, null, *item.start);
        clang_getSpellingLocation(clang_getRangeEnd(range), *end_file, null, null, *item.end);
        if item.file != end_file item.end = item.start;

        if result.count > 0 {
            previous := result[result.count - 1];
            item.adjacent = item.file != null && item.file == previous.file && item.start == previous.end;
        }

        array_add(*result, item);
    }

    return result, true;
}

gme_free_tokens :: (tokens: *[..] GME_Token) {
    for item: tokens.* free(item.text);
    array_free(tokens.*);
    tokens.* = type_of(tokens.*).{};
}

gme_unsupported :: (name: string, reason: string) {
    options := gm_active_options();
    if options && options.log_unsupported log("Bindings_Generator: macro % is unsupported: %\n", name, reason);
}

gme_comment :: (builder: *String_Builder, text: string) {
    for byte, index: text {
        if byte == #char "\r" {
            append(builder, "\n");
        } else if byte != 10 || index == 0 || text[index - 1] != #char "\r" {
            append(builder, *byte, 1);
        }
    }
}

gme_enclosed :: (tokens: [] GME_Token) -> bool {
    if tokens.count < 2 || tokens[0].text != "(" || tokens[tokens.count - 1].text != ")" return false;

    depth := 0;

    for token, index: tokens {
        if token.kind == .Comment continue;
        if token.text == "(" depth += 1;
        if token.text == ")" depth -= 1;
        if depth < 0 || (depth == 0 && index < tokens.count - 1) return false;
    }

    return depth == 0;
}

// The parts of a macro's `condition ? when_true : when_false` written so far; `branch` is how many of `?` and `:` were seen.
GME_Conditional :: struct {
    condition: string;
    when_true: string;
    branch: int;
}

// Ends the part of the conditional that `builder` holds at `separator`, `?` or `:`; false when the separator is out of place.
gme_conditional_boundary :: (split: *GME_Conditional, builder: *String_Builder, separator: string) -> bool {
    if (separator == "?") != (split.branch == 0) return false;

    part := gme_trimmed(builder_to_string(builder));

    if split.branch == 0 split.condition = part;
    else split.when_true = part;

    reset(builder);
    split.branch += 1;

    return true;
}

// The `ifx` expression of a conditional whose last part is `when_false`; frees `when_false`.
gme_conditional_result :: (split: *GME_Conditional, when_false: string) -> string {
    otherwise := gme_trimmed(when_false);

    defer free(otherwise);

    return copy_string(tprint("ifx % then % else %", split.condition, split.when_true, otherwise));
}

// A copy of `text` without the spaces around it; frees `text`.
gme_trimmed :: (text: string) -> string {
    result := trim(text);
    copy := copy_string(result);

    free(text);

    return copy;
}

// Appends the literal at `tokens[index]` in Jai spelling and moves `index` to the last token it took in. Adjacent C string
// literals form one string; Jai has no such syntax, so their contents are merged between a single pair of quotes. A float
// constant with eight or more fractional digits is float64, so a C `float` literal keeps its type with a cast, parenthesized
// inside a longer expression (`alone` is false) because a cast's operand takes in binary operators.
gme_append_literal :: (builder: *String_Builder, tokens: [] GME_Token, index: *int, limit: int, alone: bool) -> bool {
    token := tokens[index.*];
    converted, success, was_string := convert_literal_value(token.text);

    if !success return false;

    if was_string {
        append(builder, slice(converted, 0, converted.count - 1));

        while index.* + 1 < limit && tokens[index.* + 1].kind == .Literal {
            next, next_success, next_string := convert_literal_value(tokens[index.* + 1].text);
            if !next_success || !next_string break;

            append(builder, slice(next, 1, next.count - 2));
            index.* += 1;
        }

        append(builder, "\"");
    } else if gme_float32_literal(token.text) {
        if !alone append(builder, "(");

        append(builder, "cast(float32) ");
        append(builder, converted);
        if !alone append(builder, ")");
    } else append(builder, converted);

    return true;
}

// Closes the casts in `casts` and the groups that end with the token `index`: a cast is inside the group that starts with it.
gme_close_groups :: (builder: *String_Builder, casts: *[..] int, grouping: GME_Grouping, index: int) {
    while casts.count && casts.*[casts.count - 1] == index {
        append(builder, ")");
        casts.count -= 1;
    }

    for 1..grouping.closes[index] append(builder, ")");
}

gme_macro_text :: (value: Macro_Value, enumeration: *Enum, name: string, ignore_omit: bool) -> string, bool, string {
    tokens, valid := gme_token_copy(value);

    defer gme_free_tokens(*tokens);
    if !valid return "", false, "invalid or unavailable native token view";
    if tokens.count == 0 return "", false, "empty expression";

    // `tokens` as libclang has them, by the same indexes: a comment that is left out is in neither.
    natives := NewArray(tokens.count, CXToken);

    defer array_free(natives);
    for tokens natives[it_index] = it.native;

    builder: String_Builder;

    defer free_buffers(*builder);
    start := 0;
    limit := tokens.count;

    if gme_enclosed(tokens) {
        start = 1;
        limit -= 1;
    }

    // Token indexes where a parenthesis opened before a cast closes: a cast's operand takes in binary operators in Jai, so `(T) a << b` is written `(cast(T) a) << b`.
    closes: [..] int;

    defer array_free(closes);

    grouping := gme_grouping(tokens, natives, start, limit, enumeration);

    defer array_free(grouping.opens);
    defer array_free(grouping.closes);
    // The tokens before this one are written with the parentheses that close after them.
    closed := start;

    // The parts of `condition ? when_true : when_false` outside any parenthesis, written `ifx condition then when_true else when_false`.
    split: GME_Conditional;
    depth := 0;

    defer free(split.condition);
    defer free(split.when_true);

    index := start;
    while index < limit {
        token := tokens[index];

        while closed < index {
            gme_close_groups(*builder, *closes, grouping, closed);
            closed += 1;
        }

        if depth == 0 && token.kind == .Punctuation && (token.text == "?" || token.text == ":") {
            if !gme_conditional_boundary(*split, *builder, token.text) return "", false, "unsupported nested conditional";

            index += 1;
            continue;
        }

        if index > start && !token.adjacent append(*builder, " ");

        for 1..grouping.opens[index] append(*builder, "(");

        if token.kind == .Comment {
            gme_comment(*builder, token.text);
        } else if token.kind == .Literal {
            if !gme_append_literal(*builder, tokens, *index, limit, limit - start == 1) return "", false, "unsupported literal spelling";
        } else if token.text == "(" {
            fragment: String_Builder;

            defer free_buffers(*fragment);
            converted, end := maybe_append_cast(*fragment, natives, index, enumeration);
            if converted {
                if end < index || end >= limit return "", false, "cast helper returned an invalid token extent";
                if end + 1 < limit && tokens[end + 1].text == "&" return "", false, "prefix address-of after a cast";

                text := builder_to_string(*fragment);
                first := gme_skip_casts(natives, end + 1, limit, enumeration);

                operand_end := gme_cast_operand_end(tokens, first, limit);

                if operand_end >= 0 && operand_end + 1 < limit {
                    append(*builder, "(");
                    array_add(*closes, operand_end);
                }

                append(*builder, text);
                free(text);
                index = end + 1;
                continue;
            }

            depth += 1;
            append(*builder, token.text);
        } else if token.kind == .Identifier || token.kind == .Keyword {
            replacement := false;

            for pair: TOKENS_TO_REPLACE if pair[0] == token.text {
                append(*builder, pair[1]);
                replacement = true;
                // The smallest unsigned value is written as a zero.
                if pair[1] != "0" gp_current_generator().limit_was_written = true;

                break;
            }

            if !replacement {
                if token.text == name && name.count > 0 return "", false, "self identifier";

                if token.text == "true" || token.text == "false" {
                    append(*builder, token.text);
                } else {
                    found, output, _type, parent := find_and_check_macro_identifier(token.text, enumeration, ignore_omit);
                    if !found return "", false, "unresolved identifier";

                    if parent && parent != enumeration {
                        append(*builder, gm_name(cast(*Declaration) parent));
                        append(*builder, ".");
                    }

                    append(*builder, output);
                }
            }
        } else {
            if token.text == ")" depth -= 1;
            append(*builder, token.text);
        }

        index += 1;
    }

    while closed < limit {
        gme_close_groups(*builder, *closes, grouping, closed);
        closed += 1;
    }

    if split.branch == 1 return "", false, "conditional without a second value";

    result := builder_to_string(*builder);
    if split.branch == 2 result = gme_conditional_result(*split, result);

    if result == name && name.count > 0 {
        free(result);
        return "", false, "converted value equals its macro name";
    }

    return result, true, "";
}

// The index of the first token after the casts that start at `first`: the operand of a cast that is itself a cast, as in
// `(HKEY) (ULONG_PTR) ((LONG) 1)`, ends where the innermost cast's does.
gme_skip_casts :: (tokens: [] CXToken, first: int, limit: int, enumeration: *Enum) -> int {
    while first < limit {
        inner: String_Builder;

        converted, end := maybe_append_cast(*inner, tokens, first, enumeration);

        free_buffers(*inner);
        if !converted || end < first || end >= limit break;

        first = end + 1;
    }

    return first;
}

// Whether the C literal `text`, already accepted by `convert_literal_value`, is a `float` one: it has an `f` or `F`
// suffix and is not hexadecimal, whose digits can end in `f`.
gme_float32_literal :: (text: string) -> bool {
    if text.count < 2 || text[0] == #char "\"" return false;
    if text[0] == #char "0" && (text[1] == #char "x" || text[1] == #char "X") return false;

    last := text[text.count - 1];
    return last == #char "f" || last == #char "F";
}

// The index of the last token of the operand of a cast whose operand starts at `first`: a parenthesized group or one
// name or literal. Returns -1 when the operand is anything else, such as a call or a prefix operator.
gme_cast_operand_end :: (tokens: [] GME_Token, first: int, limit: int) -> int {
    first := first;

    // `(uint64_t)-1 >> 1` casts the -1.
    while first < limit && (tokens[first].text == "-" || tokens[first].text == "+" || tokens[first].text == "~" || tokens[first].text == "!") first += 1;

    if first >= limit return -1;

    if tokens[first].text == "(" {
        depth := 0;

        for index: first..limit - 1 {
            if tokens[index].text == "(" depth += 1;
            if tokens[index].text == ")" depth -= 1;
            if depth == 0 return index;
        }

        return -1;
    }

    if tokens[first].kind != .Identifier && tokens[first].kind != .Literal return -1;

    if first + 1 < limit {
        next := tokens[first + 1].text;
        if next == "(" || next == "[" || next == "." || next == "->" return -1;
    }

    return first;
}

gme_continuation :: (text: string) -> bool {
    for byte, index: text if byte == #char "\\" && index + 1 < text.count {
        if text[index + 1] == 10 || text[index + 1] == #char "\r" return true;
    }

    return false;
}

gme_macro_form :: (value: Macro_Value, name: string) -> bool, string {
    tokens, valid := gme_token_copy(value);

    defer gme_free_tokens(*tokens);
    if !valid return false, "invalid or unavailable native token view";
    if tokens.count == 0 return false, "empty expression";

    unit := gm_token_unit();
    if !unit return false, "missing translation unit";

    previous := "";
    previous_word := false;
    previous_string := false;
    previous_operand := false;
    have_expression := false;

    for token, index: tokens {
        if gme_continuation(token.text) return false, "continuation syntax";

        if index > 0 {
            prior := tokens[index - 1];
            if prior.file && prior.file == token.file && token.start > prior.end {
                size: u64;
                bytes := clang_getFileContents(unit, token.file, *size);

                if !bytes || token.start > size return false, "unavailable token source extent";

                gap := string.{ cast(s64) (token.start - prior.end), bytes + prior.end };
                if gme_continuation(gap) return false, "continuation syntax";
            }
        }

        if token.kind == .Comment continue;

        have_expression = true;
        if token.text == "{" || token.text == "}" || token.text == "," || token.text == "\\" return false, "unsupported macro punctuation";
        if token.text == name && name.count > 0 return false, "self identifier";
        if token.text == "." || token.text == "->" return false, "identifier member syntax";
        if token.text == ")" && previous == "(" return false, "empty call syntax";

        if token.text == "&" {
            if !previous_operand return false, "prefix address-of";
        }

        is_string := false;

        if token.kind == .Literal {
            _converted, success, string_value := convert_literal_value(token.text);
            if !success return false, "unsupported literal conversion";
            is_string = string_value;
        }

        word := token.kind == .Identifier || token.kind == .Keyword;
        if (word || is_string) && (previous_word || previous_string) && !(is_string && previous_string) return false, "adjacent identifier/string concatenation";

        previous = token.text;
        previous_word = word;
        previous_string = is_string;
        previous_operand = word || token.kind == .Literal || token.text == ")" || token.text == "]";
    }

    if !have_expression return false, "empty expression";

    return true, "";
}

gme_is_evaluated_value :: (literal: *Literal) -> bool {
    kind := literal.literal_kind;

    return kind == .INTEGER || kind == .UNSIGNED_INTEGER || kind == .FLOAT || kind == .STRING || kind == .NULL;
}

// Checks a macro whose literal already holds its evaluated value: the value is read from the native result again and kept.
gme_check_evaluated_macro :: (declaration: *Declaration) {
    if declaration.macro_value_result != .NEEDS_CHECKING return;

    evaluated, native_type, available, supported := gm_evaluate_macro_declaration(declaration);
    if !available return;

    if !supported || !evaluated || !native_type {
        gme_unsupported(declaration.name, "native expression cannot be represented");
        declaration.macro_value_result = .DISCARD;

        return;
    }

    gme_keep_value(declaration, evaluated, native_type);
}

gme_check_macro :: (declaration: *Declaration) {
    if !declaration || declaration.kind != .MACRO_DEFINITION || !declaration.expression || declaration.expression.kind != .LITERAL {
        gm_input_error("macro validation requires a macro literal declaration");
        return;
    }

    literal := cast(*Literal) declaration.expression;

    // A macro that validation already evaluated holds its value, not its tokens; the native result is read again by name.
    if gme_is_evaluated_value(literal) {
        gme_check_evaluated_macro(declaration);
        return;
    }

    if literal.literal_kind != .MACRO {
        gm_input_error("macro validation requires replacement-token storage");
        return;
    }

    if declaration.macro_value_result != .NEEDS_CHECKING return;

    if !gm_tokens_valid(literal.macro_value.tokens) return;

    evaluated, native_type, available, supported := gm_evaluate_macro_declaration(declaration);
    // An absent exact parse receipt or native environment is not a conversion
    // decision. The canonical evaluator diagnoses that unavailable dependency.
    if !available return;

    if !supported || !evaluated || !native_type {
        // A pointer constant such as `((void *) -1)` has no evaluated value to keep, but its cast spelling converts as it is.
        if gme_pointer_cast_macro(literal.macro_value, declaration.name, gm_macro_probe_is_pointer) {
            declaration.macro_value_result = .KEEP;
            return;
        }

        gme_unsupported(declaration.name, "native expression cannot be represented");
        declaration.macro_value_result = .DISCARD;

        return;
    }

    // A macro written through a function-like macro has its value read from the native expansion; it is bound only when asked.
    options := gm_active_options();
    if !(options && options.bind_function_like_macro_uses) && gme_calls_function_like_macro(literal.macro_value) {
        gme_unsupported(declaration.name, "uses a function-like macro");
        declaration.macro_value_result = .DISCARD;

        return;
    }

    form, reason := gme_macro_form(literal.macro_value, declaration.name);
    if !form {
        // A spelling that has no Jai form, such as one split over lines, still has an exact native value.
        if evaluated.literal_kind == .INTEGER || evaluated.literal_kind == .UNSIGNED_INTEGER {
            gme_keep_value(declaration, evaluated, native_type);

            return;
        }

        gme_unsupported(declaration.name, reason);
        declaration.macro_value_result = .DISCARD;

        return;
    }

    if evaluated.literal_kind != .INTEGER && evaluated.literal_kind != .UNSIGNED_INTEGER && evaluated.literal_kind != .FLOAT && evaluated.literal_kind != .STRING && evaluated.literal_kind != .NULL {
        gme_unsupported(declaration.name, "unsupported evaluated literal category");
        declaration.macro_value_result = .DISCARD;
        return;
    }

    // The complement of an integer depends on the width of its C type, which an untyped constant does not have, so
    // the exact native value is kept: `~0U` is 0xffffffff, not -1, and so is `~(1U << 4)`.
    if (evaluated.literal_kind == .INTEGER || evaluated.literal_kind == .UNSIGNED_INTEGER) && gme_complement_has_width(literal.macro_value, native_type) {
        gme_keep_value(declaration, evaluated, native_type);

        return;
    }

    // An unsigned value with the top bit of its C type set means that value only at that width, which an untyped
    // constant does not have, so it is kept with its type: `0xffffffff` is an `unsigned int`, a `u32`.
    if gme_unsigned_top_bit(evaluated, native_type) {
        gme_keep_value(declaration, evaluated, native_type);

        return;
    }

    // C's types give the operators another value than the untyped constants of Jai do: `(-1U / 2)` is 2147483647. A name stands
    // for a constant that is right by itself.
    if evaluated.literal_kind != .STRING && evaluated.literal_kind != .NULL && !gm_macro_probe_is_exact && !gme_is_name(literal.macro_value) {
        gme_keep_value(declaration, evaluated, native_type);

        return;
    }

    text, converted, conversion_reason := gme_macro_text(literal.macro_value, null, declaration.name, false);

    defer free(text);

    if !converted {
        if evaluated.literal_kind == .INTEGER || evaluated.literal_kind == .UNSIGNED_INTEGER || evaluated.literal_kind == .FLOAT {
            // The spelling has no Jai equivalent (for example sizeof), but the
            // native value is exact: keep the macro as that constant.
            gme_keep_value(declaration, evaluated, native_type);

            return;
        }

        gme_unsupported(declaration.name, conversion_reason);
        declaration.macro_value_result = .DISCARD;

        return;
    }

    // Otherwise keep the public token expression and any caller-supplied type intact.
    // Validation's established public mutation is the conversion decision.
    declaration.macro_value_result = .KEEP;
}

// Whether the macro converts to a cast to a pointer type, such as a failure marker or a signal handler constant.
// `pointer_typed` is whether the compiler read the macro as a pointer: a cast to a typedef of a pointer type, such as
// `((__sighandler_t) 1)`, only shows it there.
gme_pointer_cast_macro :: (value: Macro_Value, name: string, pointer_typed: bool) -> bool {
    text, converted, _ := gme_macro_text(value, null, name, false);

    defer free(text);
    return converted && (begins_with(text, "cast(*") || begins_with(text, "cast,trunc(*") || (pointer_typed && (begins_with(text, "cast(") || begins_with(text, "cast,trunc("))));
}

// Whether the macro is one name, which parentheses can enclose.
gme_is_name :: (value: Macro_Value) -> bool {
    tokens, ok := gme_token_copy(value);

    defer gme_free_tokens(*tokens);
    if !ok return false;

    names := 0;

    for token: tokens {
        if token.kind == .Identifier names += 1;
        else if token.text != "(" && token.text != ")" && token.kind != .Comment return false;
    }

    return names == 1;
}

// Whether the macro takes the complement of an integer whose C type has a width an untyped constant lacks: the
// complement of one literal, such as `(~0U)`, whose width comes from its suffix, or of any expression of an unsigned
// type, such as `(~(1U << 4))`, which is 0xffffffef and not -17.
gme_complement_has_width :: (value: Macro_Value, type: *CType) -> bool {
    if type && type.number_flags && !(type.number_flags & (.SIGNED | .FLOAT)) {
        tokens, ok := gme_token_copy(value);

        defer gme_free_tokens(*tokens);

        if ok for token: tokens if token.text == "~" return true;
    }

    return gme_complement_of_literal(value);
}

// Whether the macro is the complement of one integer literal, such as `(~0U)`, whose width comes from its suffix.
gme_complement_of_literal :: (value: Macro_Value) -> bool {
    tokens, ok := gme_token_copy(value);

    defer gme_free_tokens(*tokens);

    if !ok return false;

    complement := false;
    literals := 0;

    for token: tokens {
        if token.text == "~" complement = true;
        else if token.kind == .Literal literals += 1;
        else if token.text != "(" && token.text != ")" return false;
    }

    return complement && literals == 1;
}

// Whether `value` is an integer of the unsigned integer type `type` with that type's top bit set, as `0xffffffff` is
// for `unsigned int`. Such a value is written with its type.
gme_unsigned_top_bit :: (value: *Literal, type: *CType) -> bool {
    if !value || !type || !type.number_flags || (type.number_flags & (.SIGNED | .FLOAT)) || type.size < 1 || type.size > 8 return false;

    bits: u64;
    if value.literal_kind == .UNSIGNED_INTEGER bits = value.uint_value;
    else if value.literal_kind == .INTEGER bits = (cast(*u64) *value.int_value).*;
    else return false;

    return (bits >> cast(u64) (type.size * 8 - 1)) & 1 == 1;
}

// Keeps a macro as its evaluated value, with the native type the value was read as.
gme_keep_value :: (declaration: *Declaration, evaluated: *Literal, native_type: *CType) {
    declaration.expression = cast(*Expression) evaluated;
    declaration.type = native_type;
    declaration.macro_value_result = .KEEP;
}

// Whether the replacement list calls a function-like macro: a name, not a keyword such as `sizeof`, that an opening
// parenthesis follows.
gme_calls_function_like_macro :: (value: Macro_Value) -> bool {
    tokens, valid := gme_token_copy(value);

    defer gme_free_tokens(*tokens);
    if !valid return false;

    for token, index: tokens {
        if token.kind == .Identifier && index + 1 < tokens.count && tokens[index + 1].text == "(" return true;
    }

    return false;
}
