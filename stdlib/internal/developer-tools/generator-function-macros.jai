// Function-like macros as inline procedures, with `bind_function_like_macros`.
//
// A macro is bound when its body gives the type of every parameter: a cast of the parameter, a function or another
// bound macro it is passed to, or a typed operand beside it (a cast, a typed parameter, an object-like macro whose
// value is a cast, or a bound macro's result). `function_like_macro_types` gives the types a body does not.
//
// The types are checked by the compiler: the headers are parsed once more with a variable of each parameter's type
// and a call of the macro on them, which also gives the result type. A macro that does not compile, whose types have
// no Jai spelling, or whose body uses a name the bindings do not declare is left out, and so is a macro that calls it.
// `log_unsupported` logs the reason.
//
// A comma expression is a statement for each part, and returns the last. An assignment returns nothing.
//
// With `bind_type_macros`, an object-like macro whose body is a C type is a name for the type. The same parse gives it.
#scope_module

// A function-like macro of the headers, or one that names a type, as its tokens.
Function_Macro :: struct {
    name: string;
    names_type: bool;
    omitted: bool; // A visitor leaves it out.
    parameters: [..] string;
    body: [..] Function_Macro_Token;
    location: Location;
    comment: Notes.Note;
}

Function_Macro_Token :: struct {
    text: string;
    kind: CXTokenKind;
}

// Keeps the function-like macro `cur` for [binding_function_macros] when the options bind them.
gm_record_function_macro :: (cur: CXCursor) {
    options := gm_active_options();
    if !options || !options.bind_function_like_macros return;

    texts, found := fm_macro_tokens(cur, options);

    defer array_free(texts);
    // NAME ( parameters ) body
    if !found || texts.count < 4 || texts[1].text != "(" return;

    session := gm_current_session();
    macro: Function_Macro;
    at := 2;

    if texts[at].text != ")" {
        while true {
            if at >= texts.count || texts[at].kind != .Identifier return;

            Generator_Session.append_movable_owned(session, *macro.parameters, Generator_Session.copy_text(session, texts[at].text));
            at += 1;

            if at >= texts.count return;
            if texts[at].text == ")" break;
            if texts[at].text != "," return;

            at += 1;
        }
    }

    at += 1;
    if at >= texts.count return;

    body := array_view(texts, at);
    // Stringizing, token pasting and variadic arguments have no procedure form.
    for body if it.text == "#" || it.text == "##" || it.text == "__VA_ARGS__" {
        gme_unsupported(texts[0].text, "`#`, `##` and variadic arguments work on the text of a call");
        return;
    }

    fm_keep_macro(cur, *macro, texts[0].text, body);
}

// Keeps the object-like macro `cur` for [binding_function_macros] when its body can be a type and the options bind them.
gm_record_type_macro :: (cur: CXCursor) {
    options := gm_active_options();
    if !options || !options.bind_type_macros return;

    texts, found := fm_macro_tokens(cur, options);

    defer array_free(texts);
    if !found || texts.count < 2 return;

    body := array_view(texts, 1);

    for body {
        if it.kind == .Identifier || (it.text == "*" && it_index) continue;
        if it.kind != .Keyword || !array_find(TYPE_KEYWORDS, it.text) return;
    }

    macro: Function_Macro;
    macro.names_type = true;
    fm_keep_macro(cur, *macro, texts[0].text, body);
}

// Offers the kept macros to the visitors of `options`, each as a macro definition without a value.
fm_visit_macros :: (generator: *Generator, options: *Generate_Bindings_Options) {
    for *macro: generator.function_macros {
        declaration: Declaration;
        declaration.kind = .MACRO_DEFINITION;
        declaration.name = macro.name;
        declaration.output_name = macro.name;
        declaration.location = macro.location;

        if options.visitor_with_data options.visitor_with_data(*declaration, null, options.visitor_data);
        if options.visitor options.visitor(*declaration, null);

        macro.omitted = (declaration.decl_flags & .OMIT_FROM_OUTPUT) != 0;
    }
}

// Appends the bound function-like macros as inline procedures. `existing` holds the declarations already written,
// whose names a macro must not take.
binding_function_macros :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options, existing: [] *Declaration) {
    if !generator.function_macros.count return;

    session := gm_current_session();
    if !session || !session.parse_input || !generator.translation_unit return;

    state: FM_State;
    state.generator = generator;
    state.options = options;
    state.input = session.parse_input;

    defer fm_release(*state);

    fm_read_unit(*state);
    array_reserve(*state.entries, generator.function_macros.count);

    for *generator.function_macros fm_read_macro(*state, it);

    for *entry: state.entries if entry.tree && !entry.rejected fm_find_callees(*state, entry, entry.tree);

    // Each round types what the last probe made known, and probes the macros whose parameters are all typed.
    while true {
        changed := true;
        while changed {
            changed = false;

            for *entry: state.entries {
                if entry.rejected || entry.probed || !entry.tree continue;
                if fm_infer(*state, entry, entry.tree) changed = true;
            }
        }

        ready: [..] *FM_Entry;

        defer array_free(ready);

        for *entry: state.entries {
            if entry.rejected || entry.probed continue;

            entry.untyped = "";
            for type, index: entry.parameter_c if !type {
                entry.untyped = entry.macro.parameters[index];
                break;
            }

            if !entry.untyped array_add(*ready, entry);
        }

        if !ready.count break;
        if !fm_probe(*state, ready) return;
    }

    for *entry: state.entries {
        if entry.rejected || !entry.probed || entry.failed continue;
        entry.text = ifx entry.macro.names_type then sprint("% :: %;\n", entry.macro.name, entry.cast_jai[0]) else fm_procedure(*state, entry);
        if !entry.text fm_fail(entry, "its body has no Jai form");
    }

    // A macro is left out with every macro that calls it.
    changed := true;
    while changed {
        changed = false;

        for *entry: state.entries {
            if !fm_bound(entry) continue;

            for callee: entry.callees {
                if fm_bound(*state.entries[callee]) continue;
                fm_fail(entry, sprint("it uses %, which is left out", state.entries[callee].macro.name));
                changed = true;
                break;
            }
        }
    }

    for *entry: state.entries {
        if !fm_bound(entry) {
            // Most macros that could name a type are values.
            if options.log_unsupported && !entry.macro.omitted && !entry.macro.names_type fm_log_reason(entry);
            continue;
        }

        clash := avoid_reserved_names(entry.macro.name) != entry.macro.name;
        for declaration: existing if declaration && (declaration.name == entry.macro.name || gm_name(declaration) == entry.macro.name) clash = true;
        if clash continue;

        append(builder, "\n");
        ge_set_comment_subject(entry.macro.name);
        ge_prefix_comment(builder, entry.macro.comment, false);
        ge_set_comment_subject("");
        append(builder, entry.text);
    }
}

#scope_file

// Adds an entry for `macro` with what its body says before the headers are asked. A body that cannot be read is rejected.
fm_read_macro :: (state: *FM_State, macro: *Function_Macro) {
    entry := array_add(*state.entries);
    entry.macro = macro;
    entry.index = state.entries.count - 1;
    array_resize(*entry.parameter_c, macro.parameters.count);
    array_resize(*entry.parameter_jai, macro.parameters.count);
    array_resize(*entry.given_jai, macro.parameters.count);

    parser: FM_Parser;
    parser.state = state;
    parser.tokens = macro.body;
    parser.parameters = macro.parameters;
    parser.entry = entry;

    if macro.omitted {
        entry.rejected = true;
        return;
    }

    if macro.names_type {
        // A name that is no type of the headers makes the body a value or a part of something else.
        for macro.body {
            parser.at = it_index;
            if it.text != "*" && !fm_starts_type(*parser, 0) entry.rejected = true;
        }

        array_add(*entry.casts, macro.name);

        return;
    }

    entry.tree = fm_parse_body(*parser);
    if !entry.tree || parser.failed || parser.at != parser.tokens.count {
        entry.rejected = true;
        if !entry.reason entry.reason = ifx parser.at < parser.tokens.count then sprint("`%` has no procedure form here", parser.tokens[parser.at].text) else "its body is not an expression";
        return;
    }

    for given: state.options.function_like_macro_types {
        if given.name != macro.name continue;

        for type, index: given.parameters {
            if index >= macro.parameters.count || !type continue;
            entry.given_jai[index] = type;
            entry.parameter_c[index] = fm_c_from_jai(type);
        }

        entry.result_given = given.result;
    }
}

// The tokens of the macro `cur`, its name first, without comments; false when the macro is not one to bind.
fm_macro_tokens :: (cur: CXCursor, options: *Generate_Bindings_Options) -> [..] Function_Macro_Token, bool {
    generator := gm_active_generator();
    texts: [..] Function_Macro_Token;

    if !generator || !gm_current_session() || gr_system_ignored(cur, options) return texts, false;

    file: CXFile;

    clang_getSpellingLocation(clang_getCursorLocation(cur), *file, null, null, null);
    if !file return texts, false;

    tokens: *CXToken;
    count: u32;

    clang_tokenize(generator.translation_unit, clang_getCursorExtent(cur), *tokens, *count);

    defer if tokens clang_disposeTokens(generator.translation_unit, tokens, count);

    for index: 0..cast(s64) count - 1 {
        kind := clang_getTokenKind(tokens[index]);
        if kind == .Comment continue;

        spelling := clang_getTokenSpelling(generator.translation_unit, tokens[index]);

        defer clang_disposeString(spelling);
        array_add(*texts, .{ fm_spliced(to_string(clang_getCString(spelling))), kind });
    }

    return texts, true;
}

// Adds `macro`, the macro of `cur`, to the generator's. A later definition of a name replaces an earlier one.
fm_keep_macro :: (cur: CXCursor, macro: *Function_Macro, name: string, body: [] Function_Macro_Token) {
    generator := gm_active_generator();
    session := gm_current_session();

    macro.name = Generator_Session.copy_text(session, name);
    for body Generator_Session.append_movable_owned(session, *macro.body, Function_Macro_Token.{ Generator_Session.copy_text(session, it.text), it.kind });

    fill_location(*macro.location, cur);
    gm_fill_native_comment(*macro.comment, cur, macro.location);

    for *existing: generator.function_macros {
        if existing.name != macro.name continue;
        existing.* = macro.*;
        return;
    }

    Generator_Session.append_owned(session, *generator.function_macros, macro.*);
}

// A token's spelling without the backslash-newlines inside it: libclang spells the token after a continued line with
// the backslash and the newline in front of it.
fm_spliced :: (text: string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);

    at := 0;
    while at < text.count {
        if text[at] == #char "\\" {
            next := at + 1;
            if next < text.count && text[next] == #char "\r" next += 1;

            if next < text.count && text[next] == #char "\n" {
                at = next + 1;
                continue;
            }
        }

        append(*builder, text[at]);
        at += 1;
    }

    return builder_to_string(*builder, allocator = temp);
}

FM_State :: struct {
    generator: *Generator;
    options: *Generate_Bindings_Options;
    input: *Generator_Session.Parse_Input;
    entries: [..] FM_Entry;

    // The functions and typedef names of the headers.
    functions: FM_Table.Table(string, CXType);
    typedefs: FM_Table.Table(string, bool);
    saved_context: #Context;
    probe_cursors: FM_Table.Table(string, CXCursor);
}

FM_Entry :: struct {
    macro: *Function_Macro;
    index: int;
    tree: *FM_Node;
    rejected: bool; // The body is not an expression or statement list the generator can write.
    probed: bool;
    failed: bool;
    reason: string; // The first reason to leave the macro out.
    untyped: string; // The first parameter that has no type yet.

    // C spellings of the parameter types for the probe; the Jai types of the probe, or the ones given.
    parameter_c: [..] string;
    parameter_jai: [..] string;
    given_jai: [..] string;

    // The C types written in the body's casts, and their Jai types.
    casts: [..] string;
    cast_jai: [..] string;

    callees: [..] int;

    has_result: bool;
    result_c: string;
    result_jai: string;
    result_integer: bool;
    result_given: string;

    text: string;
}

fm_fail :: (entry: *FM_Entry, reason: string) {
    entry.failed = true;
    if !entry.reason entry.reason = reason;
}

fm_log_reason :: (entry: *FM_Entry) {
    reason := entry.reason;
    if !reason && entry.untyped reason = sprint("its body gives `%` no type, which `function_like_macro_types` can", entry.untyped);
    log("Bindings_Generator: macro % is unsupported: %\n", entry.macro.name, reason);
}

fm_bound :: (entry: *FM_Entry) -> bool {
    return !entry.rejected && entry.probed && !entry.failed && entry.text.count > 0;
}

FM_Kind :: enum u8 {
    PARAMETER;
    NAME;
    NUMBER;
    TEXT;
    CHARACTER;
    CAST;
    UNARY;
    BINARY;
    TERNARY;
    MEMBER;
    INDEX;
    CALL;
    ASSIGN;
    DISCARD; // `(void) x`.
    SEQUENCE; // `a, b`.
    BLOCK;
}

FM_Node :: struct {
    kind: FM_Kind;
    text: string; // The name, literal, operator, member or cast type.
    index: int; // The parameter or the cast; for a member, 1 when written with `->`.
    children: [..] *FM_Node;
}

fm_release :: (state: *FM_State) {
    FM_Table.deinit(*state.functions);
    FM_Table.deinit(*state.typedefs);
    FM_Table.deinit(*state.probe_cursors);
}

// Reads the functions and typedef names of the generator's unit.
fm_read_unit :: (state: *FM_State) {
    state.saved_context = context;
    clang_visitChildren(clang_getTranslationUnitCursor(state.generator.translation_unit), fm_unit_cursor, state);
}

fm_unit_cursor :: (cur: CXCursor, _parent: CXCursor, data: CXClientData) -> CXChildVisitResult #c_call {
    state := cast(*FM_State) data;

    push_context state.saved_context {
        if cur.kind == .LinkageSpec || cur.kind == .UnexposedDecl return .Recurse;
        if cur.kind != .FunctionDecl && cur.kind != .TypedefDecl return .Continue;

        spelling := clang_getCursorSpelling(cur);

        defer clang_disposeString(spelling);
        name := copy_string(to_string(clang_getCString(spelling)));

        if cur.kind == .FunctionDecl FM_Table.table_set(*state.functions, name, clang_getCursorType(cur));
        else FM_Table.table_set(*state.typedefs, name, true);
    }

    return .Continue;
}

FM_Parser :: struct {
    state: *FM_State;
    entry: *FM_Entry;
    tokens: [] Function_Macro_Token;
    parameters: [] string;
    at: int;
    failed: bool;
}

fm_peek :: (parser: *FM_Parser, offset := 0) -> string {
    if parser.at + offset >= parser.tokens.count return "";
    return parser.tokens[parser.at + offset].text;
}

fm_accept :: (parser: *FM_Parser, text: string) -> bool {
    if parser.at >= parser.tokens.count || parser.tokens[parser.at].kind == .Literal || parser.tokens[parser.at].text != text return false;
    parser.at += 1;
    return true;
}

fm_expect :: (parser: *FM_Parser, text: string) {
    if !fm_accept(parser, text) parser.failed = true;
}

fm_node :: (kind: FM_Kind, text := "", children: ..*FM_Node) -> *FM_Node {
    node := New(FM_Node);
    node.kind = kind;
    node.text = text;
    for child: children array_add(*node.children, child);

    return node;
}

// Frees `node` and what is below it.
fm_free :: (node: *FM_Node) {
    for node.children fm_free(it);

    array_free(node.children);
    free(node);
}

ASSIGNMENTS :: string.["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="];

fm_parse_body :: (parser: *FM_Parser) -> *FM_Node {
    if !fm_accept(parser, "{") return fm_parse_sequence(parser);

    block := fm_node(.BLOCK);

    while !parser.failed && !fm_accept(parser, "}") {
        if parser.at >= parser.tokens.count {
            parser.failed = true;
            break;
        }

        if fm_accept(parser, ";") continue;

        statement := fm_parse_sequence(parser);
        if !statement break;

        array_add(*block.children, statement);
        fm_expect(parser, ";");
    }

    if parser.failed || !block.children.count return null;

    return block;
}

// One expression or assignment, or several with commas between them.
fm_parse_sequence :: (parser: *FM_Parser) -> *FM_Node {
    first := fm_parse_assignment(parser);
    if !first || fm_peek(parser) != "," return first;

    sequence := fm_node(.SEQUENCE, "", first);

    while fm_accept(parser, ",") {
        next := fm_parse_assignment(parser);

        if !next {
            fm_free(sequence);
            return null;
        }

        array_add(*sequence.children, next);
    }

    return sequence;
}

fm_parse_assignment :: (parser: *FM_Parser) -> *FM_Node {
    target := fm_parse_expression(parser);
    if !target return null;

    for op: ASSIGNMENTS {
        if !fm_accept(parser, op) continue;

        value := fm_parse_expression(parser);
        if !value return null;

        return fm_node(.ASSIGN, op, target, value);
    }

    return target;
}

fm_parse_expression :: (parser: *FM_Parser) -> *FM_Node {
    condition := fm_parse_binary(parser, 1);
    if !condition || !fm_accept(parser, "?") return condition;

    yes := fm_parse_expression(parser);

    fm_expect(parser, ":");
    no := fm_parse_expression(parser);
    if !yes || !no || parser.failed return null;

    return fm_node(.TERNARY, "", condition, yes, no);
}

fm_parse_binary :: (parser: *FM_Parser, minimum: int) -> *FM_Node {
    left := fm_parse_unary(parser);

    while left && parser.at < parser.tokens.count && parser.tokens[parser.at].kind == .Punctuation {
        op := parser.tokens[parser.at].text;
        precedence := gme_c_precedence(op);

        if precedence < minimum || precedence == 0 break;

        parser.at += 1;
        right := fm_parse_binary(parser, precedence + 1);
        if !right return null;

        left = fm_node(.BINARY, op, left, right);
    }

    return left;
}

TYPE_KEYWORDS :: string.["void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "_Bool", "bool", "const", "volatile", "struct", "union", "enum"];

fm_starts_type :: (parser: *FM_Parser, offset: int) -> bool {
    if parser.at + offset >= parser.tokens.count return false;

    token := parser.tokens[parser.at + offset];
    if token.kind == .Keyword return array_find(TYPE_KEYWORDS, token.text);
    if token.kind != .Identifier || array_find(parser.parameters, token.text) return false;

    return FM_Table.table_find_pointer(*parser.state.typedefs, token.text) != null;
}

fm_parse_unary :: (parser: *FM_Parser) -> *FM_Node {
    if parser.at >= parser.tokens.count {
        parser.failed = true;
        return null;
    }

    token := parser.tokens[parser.at];

    if token.kind == .Punctuation {
        for op: string.["-", "+", "!", "~", "&", "*"] {
            if token.text != op continue;

            parser.at += 1;
            operand := fm_parse_unary(parser);
            if !operand return null;

            return fm_node(.UNARY, op, operand);
        }

        if token.text == "(" && fm_starts_type(parser, 1) {
            parser.at += 1;

            words: [..] string;

            defer array_free(words);

            while parser.at < parser.tokens.count && parser.tokens[parser.at].text != ")" {
                word := parser.tokens[parser.at];
                if word.kind != .Keyword && word.kind != .Identifier && word.text != "*" {
                    parser.failed = true;
                    return null;
                }

                array_add(*words, word.text);
                parser.at += 1;
            }

            fm_expect(parser, ")");
            operand := fm_parse_unary(parser);
            if !operand || parser.failed return null;

            type := join(..words, " ");
            if type == "void" return fm_node(.DISCARD, "", operand);

            index := array_find_index(parser.entry.casts, type);

            if index < 0 {
                array_add(*parser.entry.casts, type);
                index = parser.entry.casts.count - 1;
            }

            cast_node := fm_node(.CAST, type, operand);
            cast_node.index = index;

            return cast_node;
        }
    }

    return fm_parse_postfix(parser);
}

array_find_index :: (array: [] string, item: string) -> int {
    for element, index: array if element == item return index;
    return -1;
}

fm_parse_postfix :: (parser: *FM_Parser) -> *FM_Node {
    base := fm_parse_primary(parser);

    while base && !parser.failed {
        if fm_accept(parser, "(") {
            call := fm_node(.CALL, "", base);

            if !fm_accept(parser, ")") {
                while true {
                    argument := fm_parse_expression(parser);

                    if !argument {
                        fm_free(call);
                        return null;
                    }

                    array_add(*call.children, argument);
                    if fm_accept(parser, ")") break;

                    fm_expect(parser, ",");

                    if parser.failed {
                        fm_free(call);
                        return null;
                    }
                }
            }

            base = call;
        } else if fm_accept(parser, "[") {
            index := fm_parse_expression(parser);
            fm_expect(parser, "]");
            if !index || parser.failed return null;
            base = fm_node(.INDEX, "", base, index);
        } else if fm_peek(parser) == "." || fm_peek(parser) == "->" {
            arrow := fm_peek(parser) == "->";

            parser.at += 1;

            if parser.at >= parser.tokens.count || parser.tokens[parser.at].kind != .Identifier {
                parser.failed = true;
                return null;
            }

            member := fm_node(.MEMBER, parser.tokens[parser.at].text, base);
            member.index = xx arrow;
            parser.at += 1;
            base = member;
        } else {
            break;
        }
    }

    return base;
}

fm_parse_primary :: (parser: *FM_Parser) -> *FM_Node {
    if parser.at >= parser.tokens.count {
        parser.failed = true;
        return null;
    }

    token := parser.tokens[parser.at];

    parser.at += 1;

    if token.kind == .Identifier {
        for name, index: parser.parameters {
            if name != token.text continue;
            node := fm_node(.PARAMETER, name);
            node.index = index;
            return node;
        }

        return fm_node(.NAME, token.text);
    }

    if token.text == "sizeof" {
        parser.at -= 1;

        argument := parser.at + 1 < parser.tokens.count && (array_find(parser.parameters, fm_peek(parser, 1)) || array_find(parser.parameters, fm_peek(parser, 2)));
        if argument parser.entry.reason = "`sizeof` of an array argument: a procedure receives the array's address";

        parser.failed = true;

        return null;
    }

    if token.kind == .Literal {
        if token.text[0] == #char "\"" {
            if parser.at < parser.tokens.count && array_find(parser.parameters, fm_peek(parser)) {
                parser.entry.reason = "it joins an argument to a string literal, which only a literal in the source can do";
                parser.failed = true;
                return null;
            }

            return fm_node(.TEXT, token.text);
        }

        if token.text[0] == #char "'" return fm_node(.CHARACTER, token.text);
        if (token.text[0] >= #char "0" && token.text[0] <= #char "9") || token.text[0] == #char "." return fm_node(.NUMBER, token.text);

        parser.failed = true;

        return null;
    }

    if token.text == "(" {
        inner := fm_parse_sequence(parser);
        fm_expect(parser, ")");
        if parser.failed return null;
        return inner;
    }

    parser.failed = true;

    return null;
}

// The entry of the function-like macro `name`, or null.
fm_macro :: (state: *FM_State, name: string) -> *FM_Entry {
    for *entry: state.entries if entry.macro.name == name return entry;
    return null;
}

fm_find_callees :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node) {
    if node.kind == .NAME {
        callee := fm_macro(state, node.text);
        if callee && callee != entry && !array_find(entry.callees, callee.index) array_add(*entry.callees, callee.index);
    }

    for child: node.children fm_find_callees(state, entry, child);
}

// The C type of `node` when the body gives it one, or "".
fm_typed :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node) -> string {
    if node.kind == .CAST return node.text;
    if node.kind == .PARAMETER return entry.parameter_c[node.index];

    if node.kind == .NAME return fm_object_macro_cast(state, node.text);

    if node.kind == .CALL && node.children[0].kind == .NAME {
        callee := fm_macro(state, node.children[0].text);
        if callee && callee.probed && !callee.failed && callee.has_result return callee.result_c;
    }

    return "";
}

// The C type of the object-like macro `name` when its value is a cast, or "".
fm_object_macro_cast :: (state: *FM_State, name: string) -> string {
    for member: state.generator.global_scope.members {
        if !member || member.kind != .MACRO_DEFINITION || member.name != name || !member.expression continue;
        if member.expression.kind != .LITERAL continue;

        literal := cast(*Literal) member.expression;
        if literal.literal_kind != .MACRO continue;

        tokens, ok := gme_token_copy(literal.macro_value);

        defer {
            for token: tokens free(token.text);
            array_free(tokens);
        }

        if !ok return "";

        texts: [..] Function_Macro_Token;

        defer array_free(texts);
        for token: tokens array_add(*texts, .{ token.text, token.kind });

        scratch: FM_Entry;
        parser: FM_Parser;
        parser.state = state;
        parser.tokens = texts;
        parser.entry = *scratch;
        tree := fm_parse_expression(*parser);
        if !tree || parser.failed || parser.at != texts.count || tree.kind != .CAST return "";

        return tree.text;
    }

    return "";
}

COMBINING :: string.["+", "-", "*", "/", "%", "&", "|", "^", "==", "!=", "<", ">", "<=", ">="];

// Types the parameters that `node` gives types to; returns whether one was typed.
fm_infer :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node) -> bool {
    changed := false;
    for child: node.children if fm_infer(state, entry, child) changed = true;

    if node.kind == .CAST {
        operand := node.children[0];
        if operand.kind == .PARAMETER && fm_type_parameter(state, entry, operand.index, node.text) changed = true;
    }

    if node.kind == .CALL && node.children[0].kind == .NAME {
        name := node.children[0].text;
        arguments := array_view(node.children, 1);
        is_function, function := FM_Table.table_find(*state.functions, name);
        callee := fm_macro(state, name);

        for argument, index: arguments {
            if argument.kind != .PARAMETER || entry.parameter_c[argument.index] continue;

            type: string;

            if callee && callee.macro.parameters.count == arguments.count {
                type = callee.parameter_c[index];
            } else if is_function && index < clang_getNumArgTypes(function) {
                spelling := clang_getTypeSpelling(clang_getArgType(function, cast(u32) index));

                defer clang_disposeString(spelling);
                type = copy_string(to_string(clang_getCString(spelling)));
            }

            if type && fm_type_parameter(state, entry, argument.index, type) changed = true;
        }
    }

    if node.kind == .BINARY && array_find(COMBINING, node.text) {
        for side: 0..1 {
            operand := node.children[side];
            if operand.kind != .PARAMETER || entry.parameter_c[operand.index] continue;

            type := fm_typed(state, entry, node.children[1 - side]);
            if type && fm_type_parameter(state, entry, operand.index, type) changed = true;
        }
    }

    return changed;
}

fm_type_parameter :: (state: *FM_State, entry: *FM_Entry, index: int, type: string) -> bool {
    if entry.parameter_c[index] return false;

    for replacement: state.options.function_like_macro_parameter_types {
        if fm_same_c(fm_c_from_jai(replacement[0]), type) {
            entry.given_jai[index] = replacement[1];
            entry.parameter_c[index] = fm_c_from_jai(replacement[1]);
            return true;
        }
    }

    entry.parameter_c[index] = type;

    return true;
}

fm_same_c :: (a: string, b: string) -> bool {
    i, j := 0, 0;

    while true {
        while i < a.count && a[i] == #char " " i += 1;
        while j < b.count && b[j] == #char " " j += 1;
        if i == a.count || j == b.count return i == a.count && j == b.count;
        if a[i] != b[j] return false;

        i += 1;
        j += 1;
    }

    return false;
}

// The C spelling of the Jai type `type`, for the probe.
fm_c_from_jai :: (type: string) -> string {
    if type.count > 1 && type[0] == #char "*" return sprint("% *", fm_c_from_jai(slice(type, 1, type.count - 1)));

    if type == "s8" return "signed char";
    if type == "u8" return "unsigned char";
    if type == "s16" return "short";
    if type == "u16" return "unsigned short";
    if type == "s32" return "int";
    if type == "u32" return "unsigned int";
    if type == "s64" return "long long";
    if type == "u64" return "unsigned long long";
    if type == "float32" return "float";
    if type == "float64" return "double";
    if type == "bool" return "_Bool";

    return type;
}

PROBE_PREFIX :: "__jai_fm_";

// Checks `ready` in one parse of the headers, and reads their types.
fm_probe :: (state: *FM_State, ready: [] *FM_Entry) -> bool {
    lines: String_Builder;
    owners: [..] int;

    defer free_buffers(*lines);
    defer array_free(owners);

    for entry: ready {
        for type, index: entry.parameter_c {
            print_to_builder(*lines, "extern % *%a_%_%;\n", type, PROBE_PREFIX, entry.index, index);
            array_add(*owners, entry.index);
        }

        for type, index: entry.casts {
            print_to_builder(*lines, "extern % *%c_%_%;\n", type, PROBE_PREFIX, entry.index, index);
            array_add(*owners, entry.index);
        }

        entry.probed = true;
        if entry.macro.names_type continue;

        print_to_builder(*lines, "static void %s_%(void) { %(", PROBE_PREFIX, entry.index, entry.macro.name);
        for 0..entry.parameter_c.count - 1 print_to_builder(*lines, "%(*%a_%_%)", ifx it then ", " else "", PROBE_PREFIX, entry.index, it);

        append(*lines, "); }\n");
        array_add(*owners, entry.index);
    }

    if lines.failed return false;

    text := builder_to_string(*lines);
    unit, first_line := binding_parse_probe_source(state.input, state.generator, text);

    if !unit return false;

    defer clang_disposeTranslationUnit(unit);

    for index: 0..cast(s64) clang_getNumDiagnostics(unit) - 1 {
        diagnostic := clang_getDiagnostic(unit, cast(u32) index);

        defer clang_disposeDiagnostic(diagnostic);
        severity := clang_getDiagnosticSeverity(diagnostic);
        if severity != .Error && severity != .Fatal continue;

        file: CXFile;
        line: u32;

        clang_getExpansionLocation(clang_getDiagnosticLocation(diagnostic), *file, *line, null, null);

        owner := cast(s64) line - first_line;
        if owner < 0 || owner >= owners.count continue;

        message := clang_getDiagnosticSpelling(diagnostic);

        defer clang_disposeString(message);
        fm_fail(*state.entries[owners[owner]], copy_string(to_string(clang_getCString(message))));
    }

    FM_Table.table_reset(*state.probe_cursors);
    state.saved_context = context;
    clang_visitChildren(clang_getTranslationUnitCursor(unit), fm_probe_cursor, state);

    for entry: ready {
        if entry.failed continue;

        for index: 0..entry.parameter_c.count - 1 {
            if entry.given_jai[index] {
                entry.parameter_jai[index] = entry.given_jai[index];
                continue;
            }

            entry.parameter_jai[index] = fm_variable_type(state, tprint("%a_%_%", PROBE_PREFIX, entry.index, index));
            if !entry.parameter_jai[index] fm_fail(entry, sprint("the bindings have no type `%`", entry.parameter_c[index]));
        }

        array_resize(*entry.cast_jai, entry.casts.count);

        for index: 0..entry.casts.count - 1 {
            entry.cast_jai[index] = fm_variable_type(state, tprint("%c_%_%", PROBE_PREFIX, entry.index, index));
            if !entry.cast_jai[index] fm_fail(entry, sprint("the bindings have no type `%`", entry.casts[index]));
        }

        if entry.macro.names_type continue;

        found, function := FM_Table.table_find(*state.probe_cursors, tprint("%s_%", PROBE_PREFIX, entry.index));
        if !found {
            fm_fail(entry, "the compiler does not read a call of it");
            continue;
        }

        statement := fm_statement(function);
        if clang_Cursor_isNull(statement) != 0 || statement.kind == .CompoundStmt continue;

        type := clang_getCursorType(statement);
        if type.kind == .Void || type.kind == .Invalid continue;

        spelling := clang_getTypeSpelling(type);

        entry.result_c = copy_string(to_string(clang_getCString(spelling)));
        clang_disposeString(spelling);

        entry.has_result = true;
        entry.result_integer = clang_getCanonicalType(type).kind == .Int;
        entry.result_jai = fm_jai_type(state, type);
        if !entry.result_jai fm_fail(entry, sprint("the bindings have no type `%`", entry.result_c));
    }

    return true;
}

fm_probe_cursor :: (cur: CXCursor, _parent: CXCursor, data: CXClientData) -> CXChildVisitResult #c_call {
    state := cast(*FM_State) data;

    push_context state.saved_context {
        if cur.kind != .VarDecl && cur.kind != .FunctionDecl return .Continue;

        spelling := clang_getCursorSpelling(cur);

        defer clang_disposeString(spelling);
        name := to_string(clang_getCString(spelling));
        if begins_with(name, PROBE_PREFIX) FM_Table.table_set(*state.probe_cursors, copy_string(name), cur);
    }

    return .Continue;
}

// The statement that calls the macro in the probe function `function`.
fm_statement :: (function: CXCursor) -> CXCursor {
    children := native_children(function);

    defer array_free(children);

    for child: children {
        if child.kind != .CompoundStmt continue;

        statements := native_children(child);

        defer array_free(statements);
        if statements.count return statements[0];
    }

    return clang_getNullCursor();
}

fm_variable_type :: (state: *FM_State, name: string) -> string {
    found, variable := FM_Table.table_find(*state.probe_cursors, name);
    if !found return "";

    type := clang_getCursorType(variable);
    if type.kind != .Pointer return "";

    return fm_jai_type(state, clang_getPointeeType(type));
}

// The Jai spelling of a type of the probe, by the names the bindings give it, or "" when it has none.
fm_jai_type :: (state: *FM_State, type: CXType) -> string {
    generator := state.generator;

    if type.kind == .Elaborated return fm_jai_type(state, clang_Type_getNamedType(type));

    if type.kind == .Pointer {
        pointee := clang_getPointeeType(type);
        canonical := clang_getCanonicalType(pointee);

        if canonical.kind == .FunctionProto || canonical.kind == .FunctionNoProto return "";

        inner := fm_jai_type(state, pointee);
        if !inner return "";

        return sprint("*%", inner);
    }

    if type.kind == .Typedef || type.kind == .Record || type.kind == .Enum {
        declaration := clang_getTypeDeclaration(type);
        spelling := clang_getCursorSpelling(declaration);

        defer clang_disposeString(spelling);
        name := to_string(clang_getCString(spelling));

        for member: generator.global_scope.members {
            if !member || member.name != name || (member.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;
            if type.kind == .Typedef && member.kind != .TYPEDEF continue;
            if type.kind == .Record && member.kind != .STRUCT continue;
            if type.kind == .Enum && member.kind != .ENUM continue;

            return gm_name(member);
        }

        if type.kind == .Typedef return fm_jai_type(state, clang_getTypedefDeclUnderlyingType(declaration));

        return "";
    }

    slot := gm_scalar_slot(generator, type);
    if !slot || !slot.* return "";

    return type_to_string(slot.*, null);
}

FM_Level :: enum u8 {
    PRIMARY;
    UNARY;
    BINARY;
    TERNARY;
}

FM_Text :: struct {
    text: string;
    level: FM_Level;
}

fm_wrap :: (value: FM_Text, highest: FM_Level) -> string {
    if value.level <= highest return value.text;
    return sprint("(%)", value.text);
}

COMPARISONS :: string.["==", "!=", "<", ">", "<=", ">=", "&&", "||"];
ARITHMETIC :: string.["+", "-", "*", "/", "%", "<<", ">>", "&", "|", "^"];

// The macro written as a procedure, or "" when the body has no Jai form.
fm_procedure :: (state: *FM_State, entry: *FM_Entry) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    print_to_builder(*builder, "% :: inline (", entry.macro.name);

    for name, index: entry.macro.parameters {
        print_to_builder(*builder, "%1%2: %3", ifx index then ", " else "", avoid_reserved_names(name), entry.parameter_jai[index]);
    }

    append(*builder, ")");

    tree := entry.tree;
    before: String_Builder;

    defer free_buffers(*before);

    if fm_gives_value(state, entry) {
        // Every part but the last is a statement.
        while tree.kind == .SEQUENCE {
            for part: array_view(tree.children, 0, tree.children.count - 1) if !fm_statement_text(state, entry, part, *before) return "";
            tree = tree.children[tree.children.count - 1];
        }
    } else {
        append(*builder, " {\n");
        if !fm_statement_text(state, entry, tree, *builder) return "";
        append(*builder, "}\n");

        return builder_to_string(*builder);
    }

    value, ok := fm_write(state, entry, tree);
    if !ok return "";

    comparison := (tree.kind == .BINARY && array_find(COMPARISONS, tree.text)) || (tree.kind == .UNARY && tree.text == "!");
    arithmetic := (tree.kind == .BINARY && array_find(ARITHMETIC, tree.text)) || (tree.kind == .UNARY && (tree.text == "-" || tree.text == "~"));

    result := ifx entry.result_given then entry.result_given else entry.result_jai;
    expression := value.text;

    if comparison && entry.result_integer && (!entry.result_given || entry.result_given == "bool") {
        result = "bool";
    } else if arithmetic && array_find(INTEGERS, result) {
        expression = sprint("cast(%) (%)", result, value.text);
    } else if result != entry.result_jai {
        expression = sprint("cast(%) %", result, fm_wrap(value, .PRIMARY));
    }

    print_to_builder(*builder, " -> % {\n%    return %;\n}\n", result, builder_to_string(*before, allocator = temp), expression);

    return builder_to_string(*builder);
}

// Whether the macro's body ends in a value: the value of an assignment is not returned.
fm_gives_value :: (state: *FM_State, entry: *FM_Entry) -> bool {
    if !entry.has_result return false;

    last := entry.tree;
    while last.kind == .SEQUENCE last = last.children[last.children.count - 1];

    if last.kind == .ASSIGN || last.kind == .DISCARD || last.kind == .BLOCK return false;

    if last.kind == .CALL && last.children[0].kind == .NAME {
        callee := fm_macro(state, last.children[0].text);
        // A macro that calls itself does not compile, so this ends.
        if callee && callee != entry && !callee.failed return fm_gives_value(state, callee);
    }

    return true;
}

// Appends what `node` does as statements. A value that nothing uses is left out.
fm_statement_text :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node, builder: *String_Builder) -> bool {
    if node.kind == {
        case .BLOCK; #through;
        case .SEQUENCE;
            for child: node.children if !fm_statement_text(state, entry, child, builder) return false;

            return true;

        case .DISCARD;
            return fm_statement_text(state, entry, node.children[0], builder);

        case .CALL;
            call, ok := fm_write_call(state, entry, node);
            if ok print_to_builder(builder, "    %;\n", call.text);

            return ok;

        case .ASSIGN;
            if fm_in_parameter(node.children[0]) {
                fm_fail(entry, "it assigns to its argument");
                return false;
            }

            target, a := fm_write(state, entry, node.children[0]);
            value, b := fm_write(state, entry, node.children[1]);

            if !a || !b return false;

            // C converts the value to the target's type, and takes a zero for a null pointer. Constants convert by themselves.
            source := node.children[1];
            converted := value.text;
            constant := source.kind == .TEXT || (source.kind == .NUMBER && converted != "0") || (source.kind == .NAME && !fm_object_macro_cast(state, source.text));

            if !constant converted = sprint("xx %", fm_wrap(value, .UNARY));

            print_to_builder(builder, "    % % %;\n", target.text, node.text, converted);

            return true;

        case;
            if !fm_calls(node) return true;

            fm_fail(entry, "it drops the value of an expression that calls a function");

            return false;
    }

    return false;
}

fm_calls :: (node: *FM_Node) -> bool {
    if node.kind == .CALL || node.kind == .ASSIGN return true;
    for child: node.children if fm_calls(child) return true;

    return false;
}

// Whether `target` is a parameter or a part of one, which in the macro is the caller's variable.
fm_in_parameter :: (target: *FM_Node) -> bool {
    node := target;
    while (node.kind == .MEMBER && !node.index) || (node.kind == .INDEX && node.children[0].kind != .PARAMETER) node = node.children[0];

    return node.kind == .PARAMETER;
}

INTEGERS :: string.["s8", "u8", "s16", "u16", "s32", "u32", "s64", "u64"];

// The value of the enumerator `name` of one of the headers' enums, written as a number.
fm_enumerator_value :: (state: *FM_State, name: string) -> string, bool {
    for member: state.generator.global_scope.members {
        if !member || member.kind != .ENUM continue;

        for value: (cast(*Enum) member).enumerates {
            if !value || value.decl_flags & .OMIT_FROM_OUTPUT || value.name != name || !value.expression continue;
            if value.expression.kind != .LITERAL continue;

            literal := cast(*Literal) value.expression;

            if literal.literal_kind == .INTEGER return sprint("%", literal.int_value), true;
            if literal.literal_kind == .UNSIGNED_INTEGER return sprint("%", literal.uint_value), true;
        }
    }

    return "", false;
}

fm_write :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node) -> FM_Text, bool {
    if node.kind == {
        case .PARAMETER;
            return .{ avoid_reserved_names(node.text), .PRIMARY }, true;

        case .NAME;
            if fm_macro(state, node.text) return .{ node.text, .PRIMARY }, true;
            if node.text == "NULL" return .{ "null", .PRIMARY }, true;

            found, output := find_and_check_macro_identifier(node.text);

            if !found {
                // An enumerator is an integer constant in C: its value fits the parameter it is passed to and the
                // enum it is compared with, which the enum's own constant does not.
                number, is_enumerator := fm_enumerator_value(state, node.text);
                if is_enumerator return .{ number, .PRIMARY }, true;

                fm_fail(entry, sprint("the bindings have no `%`", node.text));

                return .{}, false;
            }

            return .{ output, .PRIMARY }, true;

        case .NUMBER;
            number, ok := fm_number(node.text);

            return .{ number, .PRIMARY }, ok;

        case .TEXT;
            return .{ node.text, .PRIMARY }, true;

        case .CHARACTER;
            if node.text.count < 3 || node.text[node.text.count - 1] != #char "'" return .{}, false;

            inner := slice(node.text, 1, node.text.count - 2);
            if inner == "\"" inner = "\\\"";

            return .{ sprint("#char \"%\"", inner), .PRIMARY }, true;

        case .CAST;
            operand, ok := fm_write(state, entry, node.children[0]);
            if !ok return .{}, false;

            type := entry.cast_jai[node.index];
            child := node.children[0];

            if child.kind == .PARAMETER && entry.parameter_jai[child.index] == type return operand, true;

            return .{ sprint("cast(%) %", type, fm_wrap(operand, .UNARY)), .UNARY }, true;

        case .UNARY;
            child := node.children[0];

            if node.text == "!" {
                if child.kind == .UNARY && child.text == "!" {
                    inner, ok := fm_write(state, entry, child.children[0]);
                    if !ok return .{}, false;
                    return .{ sprint("% != 0", fm_wrap(inner, .UNARY)), .BINARY }, true;
                }

                operand, ok := fm_write(state, entry, child);
                if !ok return .{}, false;

                return .{ sprint("% == 0", fm_wrap(operand, .UNARY)), .BINARY }, true;
            }

            operand, ok := fm_write(state, entry, child);
            if !ok return .{}, false;

            if node.text == "&" return .{ sprint("*%", fm_wrap(operand, .PRIMARY)), .UNARY }, true;
            if node.text == "*" return .{ sprint("%.*", fm_wrap(operand, .PRIMARY)), .PRIMARY }, true;
            if node.text == "+" return operand, true;

            return .{ sprint("%1%2", node.text, fm_wrap(operand, .UNARY)), .UNARY }, true;

        case .BINARY;
            left, left_ok := fm_write(state, entry, node.children[0]);
            right, right_ok := fm_write(state, entry, node.children[1]);

            if !left_ok || !right_ok return .{}, false;

            return .{ sprint("% % %", fm_wrap(left, .UNARY), node.text, fm_wrap(right, .UNARY)), .BINARY }, true;

        case .TERNARY;
            condition, a := fm_write(state, entry, node.children[0]);
            yes, b := fm_write(state, entry, node.children[1]);
            no, c := fm_write(state, entry, node.children[2]);

            if !a || !b || !c return .{}, false;

            return .{ sprint("ifx % then % else %", fm_wrap(condition, .BINARY), fm_wrap(yes, .BINARY), fm_wrap(no, .BINARY)), .TERNARY }, true;

        case .MEMBER;
            base, ok := fm_write(state, entry, node.children[0]);
            if !ok return .{}, false;

            return .{ sprint("%.%", fm_wrap(base, .PRIMARY), avoid_reserved_names(node.text)), .PRIMARY }, true;

        case .INDEX;
            base, a := fm_write(state, entry, node.children[0]);
            index, b := fm_write(state, entry, node.children[1]);

            if !a || !b return .{}, false;

            return .{ sprint("%[%]", fm_wrap(base, .PRIMARY), index.text), .PRIMARY }, true;

        case .CALL;
            if node.children[0].kind == .NAME {
                used := fm_macro(state, node.children[0].text);

                if used && !used.failed && !fm_gives_value(state, used) {
                    fm_fail(entry, sprint("it uses the value of %, which assigns", used.macro.name));
                    return .{}, false;
                }
            }

            call, ok := fm_write_call(state, entry, node);

            return call, ok;

        case .ASSIGN;
            fm_fail(entry, "it uses the value of an assignment");
            return .{}, false;

        case .SEQUENCE;
            fm_fail(entry, "it uses the value of a comma expression inside another expression");
            return .{}, false;

        case .DISCARD; #through;
        case .BLOCK;
            // Statement lists are written by `fm_statement_text`, never as an expression.
            return .{}, false;
    }

    return .{}, false;
}

fm_write_call :: (state: *FM_State, entry: *FM_Entry, node: *FM_Node) -> FM_Text, bool {
    // A call through a function pointer, `(*f)(x)`, is `f(x)`.
    callee_node := node.children[0];
    if callee_node.kind == .UNARY && callee_node.text == "*" callee_node = callee_node.children[0];

    callee, ok := fm_write(state, entry, callee_node);
    if !ok return .{}, false;

    builder: String_Builder;

    defer free_buffers(*builder);
    print_to_builder(*builder, "%(", fm_wrap(callee, .PRIMARY));

    for argument, index: array_view(node.children, 1) {
        value, argument_ok := fm_write(state, entry, argument);
        if !argument_ok return .{}, false;
        print_to_builder(*builder, "%1%2", ifx index then ", " else "", value.text);
    }

    append(*builder, ")");

    return .{ builder_to_string(*builder), .PRIMARY }, true;
}

// A C number literal as Jai writes it.
fm_number :: (text: string) -> string, bool {
    hex := text.count > 2 && text[0] == #char "0" && (text[1] == #char "x" || text[1] == #char "X");
    floating := !hex && (contains(text, ".") || contains(text, "e") || contains(text, "E"));

    end := text.count;

    while end > 0 {
        last := text[end - 1];
        integer_suffix := last == #char "u" || last == #char "U" || last == #char "l" || last == #char "L";
        float_suffix := floating && (last == #char "f" || last == #char "F");

        if !integer_suffix && !float_suffix break;

        end -= 1;
    }

    digits := slice(text, 0, end);
    if !digits return "", false;

    // An octal number has no plain Jai spelling.
    if !hex && !floating && digits.count > 1 && digits[0] == #char "0" return "", false;
    if floating && digits[digits.count - 1] == #char "." return sprint("%0", digits), true;
    if floating && digits[0] == #char "." return sprint("0%", digits), true;

    return copy_string(digits), true;
}

FM_Table :: #import "Hash_Table";
#import "Basic";
#import "String";
