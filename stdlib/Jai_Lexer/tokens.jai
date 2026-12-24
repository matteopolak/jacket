// Points `lexer` at `input` and resets its position. The lexer reads `input` in place, so keep it alive while you lex.
//
// ```jai
// lexer: Lexer;
// set_input_from_string(*lexer, "x := 1;");
// assert(peek_next_token(*lexer).type == .IDENT);
// ```
// Sources: [@kujukuju/kodajai, src/shaders/hotswap/ExternalShaderLoader.jai:30], [@mariuzm/jai-lsp-scratch, server/src/lang/index.jai:490], [@lunatoid/rematch, modules/TM_JSON.jai:445]
set_input_from_string :: (lexer: *J.Lexer, input: string) {
    if lexer.should_free_input Basic.free(lexer.input);

    lexer.input = input;
    lexer.input_cursor = 0;
    lexer.should_free_input = false;
    lexer.current_line_number = 1;
    lexer.current_external_file_error_report_line_number = 1;
    lexer.current_character_index = 1;
    lexer.num_incoming_tokens = 0;
    lexer.token_array_cursor = 0;
    lexer.total_lines_processed = 0;
    lexer.nonblank_lines_processed = 0;
    lexer.previous_token_line_number = 0;
    lexer.reported_error = false;
    lexer.eof_token = .{};
}

// Reads the file at `file_path` and lexes it. Returns false if it cannot be read. The lexer frees the text when it is given new input.
//
// ```jai,skip_on(wasm)
// lexer: Lexer;
// assert(!set_input_from_file(*lexer, "no/such/file.jai"));
// ```
// Sources: [@daseinphaos/jai-outliner, main.jai:67], [@lunatoid/rematch, modules/TM_JSON.jai:443], [@daseinphaos/rematch, modules/TM_JSON.jai:443]
set_input_from_file :: (lexer: *J.Lexer, file_path: string) -> bool {
    File :: #import "File";
    text, success := File.read_entire_file(file_path);

    if !success return false;

    set_input_from_string(lexer, text);
    lexer.should_free_input = true;

    return true;
}

// Returns the next token without consuming it. Same as `token_ahead(lexer, 0)`.
// Sources: [@kujukuju/kodajai, src/shaders/hotswap/ExternalShaderLoader.jai:33], [@daseinphaos/jai-outliner, main.jai:74], [@lunatoid/rematch, modules/TM_JSON.jai:469]
peek_next_token :: (lexer: *J.Lexer) -> *J.Token {
    return token_ahead(lexer, 0);
}

// Consumes the next token.
//
// ```jai
// lexer: Lexer;
// set_input_from_string(*lexer, "a b");
// eat_token(*lexer);
// assert(peek_next_token(*lexer).ident_value.name == "b");
// ```
// Sources: [@kujukuju/kodajai, src/shaders/hotswap/ExternalShaderLoader.jai:36], [@daseinphaos/jai-outliner, main.jai:97], [@lunatoid/rematch, modules/TM_JSON.jai:478]
eat_token :: (lexer: *J.Lexer) {
    if lexer.num_incoming_tokens == 0 scan_next_token(lexer);
    lexer.token_array_cursor = (lexer.token_array_cursor + 1) % lexer.tokens.count;
    lexer.num_incoming_tokens -= 1;
}

// Returns a copy of the token most recently consumed with [eat_token], for reporting its position after you have moved on.
// Sources: [@jblow-stream-2022-01-10-delivering-value-people, 2:17:52], [@jblow-stream-2021-03-22-compiler-fixins, 2:02:36]
get_last_token :: (lexer: *J.Lexer) -> J.Token {
    return lexer.tokens[(lexer.token_array_cursor + lexer.tokens.count - 1) % lexer.tokens.count];
}

// Consumes one byte and returns a token of type `c` for it.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14]
make_one_character_token :: (lexer: *J.Lexer, c: J.Token_Type) -> *J.Token {
    result := claim_token_slot(lexer);
    result.type = c;
    eat_character(lexer);
    close_token_span(lexer, result);

    return result;
}

// Lexes an operator that may be followed by `=`: returns `augmented` (such as `+=`) when it is,
// else `c`. With `eat`, it first consumes the operator's byte; `subtractor` moves the token's start
// column back by that much, for operators whose first bytes were already consumed.
// Sources: [@jblow-stream-2019-01-29-compiler-work, 4:13:14]
check_for_equals :: (lexer: *J.Lexer, c: J.Token_Type, augmented: J.Token_Type, eat := true, subtractor: s32 = 0) -> *J.Token {
    result := claim_token_slot(lexer);
    result.type = c;
    if eat eat_character(lexer);

    if look(lexer, 0) == #char "=" {
        eat_character(lexer);
        result.type = augmented;
    }

    result.c0 -= subtractor;
    close_token_span(lexer, result);

    return result;
}

#scope_module
matches_text :: (lexer: *J.Lexer, text: string) -> bool {
    if lexer.input_cursor + text.count > lexer.input.count return false;
    for c, i: text if lexer.input[lexer.input_cursor + i] != c return false;
    return true;
}

#scope_file
J :: #import "Jai_Lexer";
Basic :: #import "Basic";
