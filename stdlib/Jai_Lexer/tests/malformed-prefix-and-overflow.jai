#import "Basic";
L :: #import "Jai_Lexer";

main :: () {
    lexer: L.Lexer;

    L.set_input_from_string(*lexer, "g");
    digit, success := L.read_hex_escape(*lexer, .ASCII_8_BIT);

    assert(!success && digit == 0 && lexer.reported_error && lexer.input_cursor == 0);
    assert(L.peek_next_character(*lexer) == #char "g");
    L.set_input_from_string(*lexer, "18446744073709551616");
    token := L.peek_next_token(*lexer);

    assert(token.type == .NUMBER && token.integer_value == 0);
    assert(lexer.reported_error && (token.value_flags & .OVERFLOWED) != 0);
    L.set_input_from_string(*lexer, "0b102");
    token = L.peek_next_token(*lexer);
    assert(token.integer_value == 2 && lexer.reported_error && lexer.input_cursor == 4);
    L.eat_token(*lexer);
    assert(L.peek_next_token(*lexer).integer_value == 2);
    L.set_input_from_string(*lexer, "1.2.3");
    token = L.peek_next_token(*lexer);
    assert(lexer.reported_error && lexer.input_cursor == 4);
    L.eat_token(*lexer);
    assert(L.peek_next_token(*lexer).integer_value == 3);
    L.set_input_from_string(*lexer, "1e+");
    token = L.peek_next_token(*lexer);
    assert(lexer.reported_error && token.type == .NUMBER);
    L.set_input_from_string(*lexer, "/* unfinished");
    assert(L.peek_next_token(*lexer).type == .END_OF_INPUT && lexer.reported_error);
    L.set_input_from_string(*lexer, "0h123");
    token = L.peek_next_token(*lexer);
    assert(lexer.reported_error);
    assert(!L.exponent_overflows_float32(0h0000000000000001));
    assert(!L.exponent_overflows_float32(0h7ff0000000000000));
    assert(!L.exponent_overflows_float32(0h7ff8000000000000));
    print("ok\n");
}

// Cites: [@daseinphaos/jai-outliner, main.jai:74], [@kujukuju/kodajai, src/shaders/hotswap/ExternalShaderLoader.jai:30]
//= stdout
//| ok
//= stderr
//| 1:1: \\x escape requires two hexadecimal digits
//| 1:21: integer literal overflow
//| 1:5: invalid binary digit
//| 1:5: number has a second decimal point
//| 1:4: exponent requires decimal digits
//| 1:14: unterminated block comment
//| 1:6: 0h float bit patterns require 4, 8, 16 or 32 digits
