// Returns the next input byte without consuming it, or -1 at the end of the input.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14], [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 2:19:15]
peek_next_character :: (lexer: *J.Lexer) -> s16 {
    if lexer.input_cursor >= lexer.input.count return -1;
    return cast(s16) lexer.input[lexer.input_cursor];
}

// Consumes one input byte and moves the line and column on. Does nothing at the end of the input.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14], [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 2:19:15]
eat_character :: (using lexer: *J.Lexer) {
    if input_cursor >= input.count return;

    c := input[input_cursor];

    input_cursor += 1;

    if c == 10 {
        current_line_number += 1;
        current_external_file_error_report_line_number = current_line_number;
        current_character_index = 1;
        total_lines_processed += 1;
    } else current_character_index += 1;
}

#scope_module
// Steps back one byte. Rescans the input from the start to recompute the line and column, so it
// takes time linear in the position.
unwind_one_character :: (lexer: *J.Lexer) {
    if lexer.input_cursor <= 0 return;

    desired := lexer.input_cursor - 1;

    lexer.input_cursor = 0;
    lexer.current_line_number = 1;
    lexer.current_character_index = 1;
    lexer.total_lines_processed = 0;
    while lexer.input_cursor < desired eat_character(lexer);
}
#scope_export

// True for a character that can begin an identifier: a letter or `_`.
//
// ```jai
// assert(starts_identifier(#char "_") && !starts_identifier(#char "7"));
// ```
starts_identifier :: inline (c: u8) -> bool {
    return (c >= #char "A" && c <= #char "Z") || (c >= #char "a" && c <= #char "z") || c == #char "_";
}

#scope_module
// Returns whether `c` can continue an identifier: a letter, digit or `_`.
continues_identifier :: (c: s32) -> bool {
    return c >= 0 && c <= 255 && (starts_identifier(cast(u8) c) || (c >= #char "0" && c <= #char "9"));
}
#scope_export

#scope_module
// Returns whether `c` is a decimal digit.
starts_number :: (c: s32) -> bool {
    return c >= #char "0" && c <= #char "9";
}
#scope_export

#scope_module
// Sets the token's end line and column to the lexer's position. A null token is ignored.
set_end_of_token :: (lexer: *J.Lexer, token: *J.Token) {
    if !token return;
    token.l1 = lexer.current_line_number;
    token.c1 = lexer.current_character_index;
}
#scope_export

#scope_module
// Copies `name` into the lexer's atom pool and makes it the token's identifier. Returns the copy,
// or "" with the token marked `.ERROR` when the pool is out of memory.
cached_make_atom :: (lexer: *J.Lexer, name: string, token_to_fill: *J.Token) -> J.Table_String {
    if !lexer.atom_pool.block_allocator.proc P.set_allocators(*lexer.atom_pool, context.allocator);

    data := cast(*u8) P.get(*lexer.atom_pool, name.count + 1);
    if !data {
        report_parse_error(lexer, "out of memory while copying an identifier");
        token_to_fill.type = .ERROR;
        return "";
    }

    for c, i: name data[i] = c;

    data[name.count] = 0;
    atom := cast(J.Table_String) string.{ name.count, data };

    token_to_fill.ident_value.name = atom;
    token_to_fill.ident_value.hash = 0; // The public contract leaves this hash unspecified.

    return atom;
}
#scope_export

// Consumes one hexadecimal digit of a `\x`, `\u` or `\U` escape and returns its value. Reports a
// parse error and returns `success = false` when the next byte isn't one.
get_hex_digit :: (lexer: *J.Lexer, type: J.Hex_Digit_Type) -> (value: u8, success: bool) {
    c := peek_next_character(lexer);
    value: s16 = -1;

    if c >= #char "0" && c <= #char "9" value = c - #char "0";
    else if c >= #char "A" && c <= #char "F" value = c - #char "A" + 10;
    else if c >= #char "a" && c <= #char "f" value = c - #char "a" + 10;

    if value < 0 {
        if type == .ASCII_8_BIT report_parse_error(lexer, "\\x escape requires two hexadecimal digits");
        else if type == .UNICODE_16 report_parse_error(lexer, "\\u escape requires four hexadecimal digits");
        else report_parse_error(lexer, "\\U escape requires eight hexadecimal digits");
        return 0, false;
    }

    eat_character(lexer);

    return cast(u8) value, true;
}

#scope_module
// Consumes one decimal digit of a `\d` escape and returns its value. Reports a parse error and
// returns -1 when the next byte isn't one.
get_decimal_digit :: (lexer: *J.Lexer) -> s32 {
    c := peek_next_character(lexer);
    if c < #char "0" || c > #char "9" {
        report_parse_error(lexer, "\\d escape requires three decimal digits");
        return -1;
    }

    eat_character(lexer);

    return cast(s32) (c - #char "0");
}
#scope_export

// Prints an error at the lexer's current position, formatted like `print`, and marks the lexer as having reported one.
// Sources: [@lunatoid/rematch, modules/TM_JSON.jai:501], [@daseinphaos/rematch, modules/TM_JSON.jai:501]
report_parse_error :: (lexer: *J.Lexer, format: string, arguments: ..Any) {
    lexer.reported_error = true;
    diagnostic(lexer.current_line_number, lexer.current_character_index, format, ..arguments);
}

// Like the first overload, at the position of `token`, or at the lexer's current position when `token` is null.
// Sources: [@lunatoid/rematch, modules/TM_JSON.jai:501], [@daseinphaos/rematch, modules/TM_JSON.jai:501]
report_parse_error :: (lexer: *J.Lexer, token: *J.Token, format: string, arguments: ..Any) {
    lexer.reported_error = true;
    if token diagnostic(token.l0, token.c0, format, ..arguments);
    else diagnostic(lexer.current_line_number, lexer.current_character_index, format, ..arguments);
}

#scope_module
// Prints a note at the lexer's current position, formatted like `print`, to standard error.
// Unlike [report_parse_error], it doesn't mark the lexer as having failed.
report_detail :: (lexer: *J.Lexer, format: string, arguments: ..Any) {
    diagnostic(lexer.current_line_number, lexer.current_character_index, format, ..arguments);
}
#scope_export

#scope_module
// Consumes input up to, not including, the next newline.
eat_until_newline :: (lexer: *J.Lexer) {
    while peek_next_character(lexer) >= 0 && peek_next_character(lexer) != 10 eat_character(lexer);
}
#scope_export

#scope_module
// Consumes the rest of a block comment whose `/*` was already consumed, counting nested ones.
eat_input_due_to_block_comment :: (lexer: *J.Lexer) {
    // Entry is just after the opening /*. Jai block comments nest.
    depth: s64 = 1;

    while lexer.input_cursor < lexer.input.count {
        if look(lexer, 0) == #char "/" && look(lexer, 1) == #char "*" {
            eat_character(lexer);
            eat_character(lexer);
            depth += 1;
        } else if look(lexer, 0) == #char "*" && look(lexer, 1) == #char "/" {
            eat_character(lexer);
            eat_character(lexer);
            depth -= 1;
            if depth == 0 return;
        } else eat_character(lexer);
    }

    report_parse_error(lexer, "unterminated block comment");
}
#scope_export

#scope_module
look :: (lexer: *J.Lexer, ahead: s64) -> s32 {
    at := lexer.input_cursor + ahead;
    if at < 0 || at >= lexer.input.count return -1;
    return cast(s32) lexer.input[at];
}

diagnostic :: (line: s32, column: s32, format: string, args: ..Any) {
    builder: Basic.String_Builder;

    Basic.init_string_builder(*builder);
    Basic.print_to_builder(*builder, "%:%: ", line, column);
    Basic.print_to_builder(*builder, format, ..args);
    Basic.append(*builder, "\n");
    text := Basic.builder_to_string(*builder);

    write_string(text, to_standard_error = true);
    Basic.free(text);
    Basic.free_buffers(*builder);
}

#scope_file
J :: #import "Jai_Lexer";
Basic :: #import "Basic";
P :: #import "Pool";
