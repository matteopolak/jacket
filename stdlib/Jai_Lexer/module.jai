// A lexer for Jai source text: the tokens a metaprogram can read, one at a time, with a few tokens of lookahead.
//
// Point a [Lexer] at text with [set_input_from_string] or [set_input_from_file], look at the next token with
// [peek_next_token] or [peek_token], and move on with [eat_token]. A problem in the text is printed to standard error and
// sets `reported_error`; lexing carries on.
//
// ```jai
// lexer: Lexer;
// set_input_from_string(*lexer, "count += 1;");
// assert(peek_next_token(*lexer).ident_value.name == "count");
// eat_token(*lexer);
// assert(peek_next_token(*lexer).type == .PLUS_EQUALS);
// ```

#scope_module
// The number of tokens a lexer can hold at once, which bounds how far ahead [peek_token] can look.
MAX_CONCURRENT_TOKENS :: 8;
#scope_export

#scope_module
// The longest identifier, in bytes.
MAX_IDENTIFIER_LENGTH :: 255;
#scope_export

#scope_module
// A string that lives in a lexer's pool of identifier names, and so lasts as long as the lexer's input is kept.
Table_String :: #type,isa string;
#scope_export

// The kind of a token. A one-byte punctuation token such as `+` has its character code as its type
// (`cast(Token_Type) #char "+"`); every other kind is a named member from 256 up.
// Sources: [@mariuzm/jai-lsp-scratch, server/src/lang/index.jai:49], [@daseinphaos/jai-outliner, main.jai:76], [@lunatoid/rematch, modules/TM_JSON.jai:475]
Token_Type :: enum u32 {
    IDENT :: 256;
    NUMBER;
    STRING;
    NOTE;
    ERROR;
    END_OF_INPUT;
    AND_EQUALS;
    BEGIN_ARRAY_LITERAL;
    BEGIN_STRUCT_LITERAL;
    COLON_EQUALS;
    DIVIDE_EQUALS;
    DOUBLE_COLON;
    DOUBLE_COMMA;
    DOUBLE_DOLLAR;
    DOUBLE_DOT;
    DOUBLE_MINUS;
    FAT_ARROW;
    GREATER_EQUALS;
    IS_EQUAL;
    IS_NOT_EQUAL;
    LESS_EQUALS;
    LOGICAL_AND;
    LOGICAL_AND_EQUALS;
    LOGICAL_OR;
    LOGICAL_OR_EQUALS;
    MINUS_EQUALS;
    OR_EQUALS;
    PERCENT_EQUALS;
    PLUS_EQUALS;
    POSTFIX_DEREFERENCE;
    ROTATE_LEFT;
    ROTATE_LEFT_EQUALS;
    ROTATE_RIGHT;
    ROTATE_RIGHT_EQUALS;
    SHIFT_LEFT;
    SHIFT_LEFT_EQUALS;
    SHIFT_RIGHT;
    SHIFT_RIGHT_EQUALS;
    THIN_ARROW;
    TIMES_EQUALS;
    TRIPLE_MINUS;
    XOR_EQUALS;
    KEYWORD_IF;
    KEYWORD_IFX;
    KEYWORD_THEN;
    KEYWORD_ELSE;
    KEYWORD_CASE;
    KEYWORD_FOR;
    KEYWORD_WHILE;
    KEYWORD_BREAK;
    KEYWORD_CONTINUE;
    KEYWORD_RETURN;
    KEYWORD_REMOVE;
    KEYWORD_DEFER;
    KEYWORD_PUSH_CONTEXT;
    KEYWORD_USING;
    KEYWORD_STRUCT;
    KEYWORD_UNION;
    KEYWORD_ENUM;
    KEYWORD_ENUM_FLAGS;
    KEYWORD_OPERATOR;
    KEYWORD_INLINE;
    KEYWORD_NO_INLINE;
    KEYWORD_INTERFACE;
    KEYWORD_CAST;
    KEYWORD_XX;
    KEYWORD_TRUE;
    KEYWORD_FALSE;
    KEYWORD_NULL;
    KEYWORD_CONTEXT;
}

// What kind of escape sequence [get_hex_digit] is reading, which selects its error message.
// Sources: [@lunatoid/rematch, modules/TM_JSON.jai:656], [@daseinphaos/rematch, modules/TM_JSON.jai:656]
Hex_Digit_Type :: enum u8 {
    ASCII_8_BIT :: 0;
    UNICODE_16;
    UNICODE_32;
}

// Properties of a `NUMBER` or `STRING` token's value.
// Sources: [@daseinphaos/jai-outliner, main.jai:78], [@lunatoid/rematch, modules/TM_JSON.jai:614]
Literal_Flags :: enum_flags u32 {
    // A string written with `#string`.
    HERE_STRING;
    // The token is a number.
    NUMBER;
    // A number written in hexadecimal.
    HEX;
    // A number written in binary.
    BINARY;
    // A number with a fraction or an exponent, or a `0h` bit pattern: `float64_value` holds it.
    FLOAT;
    // An integer too big for `integer_value`; the value is wrapped.
    OVERFLOWED;
    // A float written with enough digits that it should be a `float64` unless told otherwise.
    DEFAULTS_TO_FLOAT64;
    // A float that a `float32` cannot hold.
    REQUIRES_FLOAT64;
    // The part of `REQUIRES_FLOAT64` that is due to the number of significant digits, not the exponent.
    REQUIRES_FLOAT64_DUE_TO_SIGNIFICANT_DIGITS;
}

// One token, with its place in the text: `l0`, `c0` is where it starts and `l1`, `c1` just after where it ends, counted
// from line 1 and column 1.
// Sources: [@gufnz/jaimodules-jai_parser, examples/layout_test.jai:17], [@daseinphaos/jai-outliner, main.jai:76], [@lunatoid/rematch, modules/TM_JSON.jai:477]
Token :: struct {
    type: Token_Type;
    value_flags: Literal_Flags;

    l0: s32;
    c0: s32;
    l1: s32;
    c1: s32;

    // The name of an `IDENT` or keyword token.
    ident_value: struct {
        name: Table_String;
        hash: u32;
    };
    // Whether the identifier was written with a leading backtick.
    ident_is_backticked: bool;

    // The value of a `NUMBER` token: `integer_value`, or `float64_value` when `FLOAT` is set.
    integer_value: u64;
    float64_value: float64;

    // The text of a `STRING` token with its escapes decoded, or of a `NOTE` token without its `@`.
    string_value: string;
}

// The state of a lexer: the text, the position in it, and a ring of tokens already read. Make one with `lexer: Lexer;`
// and give it text with [set_input_from_string].
// Sources: [@yanchith/editor, src/editor/lang_jai.jai:35], [@daseinphaos/jai-outliner, main.jai:66], [@lunatoid/rematch, modules/TM_JSON.jai:431]
Lexer :: struct {
    input: string;
    should_free_input: bool;
    input_cursor: s64;

    current_line_number: s32 = 1;
    current_character_index: s32 = 1;
    current_external_file_error_report_line_number: s32 = 1;

    tokens: [MAX_CONCURRENT_TOKENS] Token;
    token_array_cursor: s32;
    num_incoming_tokens: s32;
    eof_token: Token;

    // Where identifier names are kept.
    atom_pool: Pool.Pool;

    reported_error: bool;

    total_lines_processed: s64;
    nonblank_lines_processed: s64;
    previous_token_line_number: s32;
}

#scope_file
#load "jai-lexer.jai";
Pool :: #import "Pool";
