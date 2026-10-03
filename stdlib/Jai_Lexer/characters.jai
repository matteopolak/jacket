// Returns the next input byte without consuming it, or -1 at the end of the input.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14], [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 2:19:15]
peek_next_character :: (lexer: *J.Lexer) -> s16 {
    if lexer.input_cursor >= lexer.input.count return -1;
    return cast(s16) lexer.input[lexer.input_cursor];
}

// Consumes one input byte and moves the line and column on. Does nothing at the end of the input.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14], [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 2:19:15]
eat_character :: (lexer: *J.Lexer) {
    if lexer.input_cursor >= lexer.input.count return;

    c := lexer.input[lexer.input_cursor];

    lexer.input_cursor += 1;

    if c == 10 {
        lexer.current_line_number += 1;
        lexer.current_external_file_error_report_line_number = lexer.current_line_number;
        lexer.current_character_index = 1;
        lexer.total_lines_processed += 1;
    } else lexer.current_character_index += 1;
}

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
