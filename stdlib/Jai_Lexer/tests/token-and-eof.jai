// Public lexer interface: input, token categories, names, values, and EOF.
#import "Basic";
Jai_Lexer :: #import "Jai_Lexer";

main :: () {
    lexer: Jai_Lexer.Lexer;

    Jai_Lexer.set_input_from_string(*lexer, "orchid 23");

    token := Jai_Lexer.peek_next_token(*lexer);

    assert(token.type == .IDENT && token.ident_value.name == "orchid");
    Jai_Lexer.eat_token(*lexer);

    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .NUMBER && token.integer_value == 23);
    Jai_Lexer.eat_token(*lexer);

    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .END_OF_INPUT);
    assert(Jai_Lexer.opens_identifier(cast(u8) #char "Q"));
    assert(!Jai_Lexer.opens_identifier(cast(u8) #char "7"));

    Jai_Lexer.set_input_from_string(*lexer, "8 <<< 3");
    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .NUMBER && token.integer_value == 8);
    Jai_Lexer.eat_token(*lexer);
    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .ROTATE_LEFT);

    Jai_Lexer.set_input_from_string(*lexer, "-> if context");
    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .RIGHT_ARROW);
    Jai_Lexer.eat_token(*lexer);
    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .KEYWORD_IF && token.type == .__FIRST_KEYWORD);
    Jai_Lexer.eat_token(*lexer);
    token = Jai_Lexer.peek_next_token(*lexer);
    assert(token.type == .KEYWORD_CONTEXT && token.type == .__LAST_KEYWORD);
    assert(cast(u32) Jai_Lexer.Token_Type.RIGHT_ARROW < cast(u32) Jai_Lexer.Token_Type.__FIRST_KEYWORD);
    print("ok\n");
}

// Cites: [@daseinphaos/jai-outliner, main.jai:74], [@daseinphaos/jai-outliner, main.jai:97]
//= stdout
//| ok
