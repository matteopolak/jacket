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

// The number of tokens a lexer can hold at once, which bounds how far ahead [peek_token] can look.
MAX_CONCURRENT_TOKENS :: 8;

// The longest identifier, in bytes.
MAX_IDENTIFIER_LENGTH :: 255;

// A string that lives in a lexer's pool of identifier names, and so lasts as long as the lexer's input is kept.
Table_String :: #type,isa string;

// The kind of a token. A one-byte punctuation token such as `+` has its character code as its type
// (`cast(Token_Type) #char "+"`); every other kind is a named member from 256 up.
// Sources: [@code-83, main.jai:76], [@code-248, modules/TM_JSON.jai:475], [@code-254, server/src/lang/index.jai:49]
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
// Sources: [@code-248, modules/TM_JSON.jai:656], [@code-84, modules/TM_JSON.jai:656]
Hex_Digit_Type :: enum u8 {
    ASCII_8_BIT :: 0;
    UNICODE_16;
    UNICODE_32;
}

// Properties of a `NUMBER` or `STRING` token's value.
// Sources: [@code-83, main.jai:78], [@code-248, modules/TM_JSON.jai:614]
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
// Sources: [@code-83, main.jai:76], [@code-248, modules/TM_JSON.jai:477], [@code-158, examples/layout_test.jai:17]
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
// Sources: [@code-83, main.jai:66], [@code-248, modules/TM_JSON.jai:431], [@code-425, src/editor/lang_jai.jai:35]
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

set_input_from_string :: Impl.set_input_from_string;
set_input_from_file :: Impl.set_input_from_file;
get_unused_token :: Impl.get_unused_token;
peek_token :: Impl.peek_token;
peek_next_token :: Impl.peek_next_token;
eat_token :: Impl.eat_token;
get_last_token :: Impl.get_last_token;
compose_new_token :: Impl.compose_new_token;
parse_ident :: Impl.parse_ident;
make_ident_or_keyword :: Impl.make_ident_or_keyword;
parse_note :: Impl.parse_note;
make_note :: Impl.make_note;
make_one_character_token :: Impl.make_one_character_token;
check_for_equals :: Impl.check_for_equals;
check_for_keyword :: Impl.check_for_keyword;
make_number :: Impl.make_number;
make_hexfloat :: Impl.make_hexfloat;
make_string_constant :: Impl.make_string_constant;
parse_here_string :: Impl.parse_here_string;
count_herestring_lines :: Impl.count_herestring_lines;
cached_make_atom :: Impl.cached_make_atom;
set_end_of_token :: Impl.set_end_of_token;
peek_next_character :: Impl.peek_next_character;
eat_character :: Impl.eat_character;
unwind_one_character :: Impl.unwind_one_character;
eat_until_newline :: Impl.eat_until_newline;
eat_input_due_to_block_comment :: Impl.eat_input_due_to_block_comment;
starts_identifier :: Impl.starts_identifier;
continues_identifier :: Impl.continues_identifier;
starts_number :: Impl.starts_number;
get_hex_digit :: Impl.get_hex_digit;
get_decimal_digit :: Impl.get_decimal_digit;
report_parse_error :: Impl.report_parse_error;
report_detail :: Impl.report_detail;
has_a_big_exponent :: Impl.has_a_big_exponent;

#scope_file
Impl :: #import "internal/jai-lexer";
Pool :: #import "Pool";
