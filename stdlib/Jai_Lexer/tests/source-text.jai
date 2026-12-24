// Source text splits into the same tokens as when jaic compiles it.
#import "Basic";
L :: #import "Jai_Lexer";

// The tokens of `source` separated by spaces: names and numbers as they are, strings as `"..."`, notes as `@[...]`.
tokens :: (lexer: *L.Lexer, source: string) -> string {
    builder: String_Builder;

    L.set_input_from_string(lexer, source);

    while true {
        token := L.peek_next_token(lexer);
        if token.type == .END_OF_INPUT break;
        if builder_string_length(*builder) append(*builder, " ");

        if token.type == .IDENT print_to_builder(*builder, "%", token.ident_value.name);
        else if token.type == .NUMBER {
            if token.value_flags & .FLOAT print_to_builder(*builder, "%", token.float64_value);
            else print_to_builder(*builder, "%", token.integer_value);
        } else if token.type == .STRING print_to_builder(*builder, "\"%\"", token.string_value);
        else if token.type == .NOTE print_to_builder(*builder, "@[%]", token.string_value);
        else if cast(u32) token.type < 256 append(*builder, cast(u8) token.type);
        else print_to_builder(*builder, "%", token.type);

        L.eat_token(lexer);
    }

    return builder_to_string(*builder);
}

main :: () {
    lexer: L.Lexer;

    // Bytes above ASCII are part of a name, in a here-string terminator too.
    assert(tokens(*lexer, "héllo := π2;") == "héllo COLON_EQUALS π2 ;");
    assert(tokens(*lexer, "#string END\nbody\nENDé\nEND\ny") == "\"body\nENDé\n\" y");
    assert(tokens(*lexer, "#string ÉND\nx\nÉND") == "\"x\n\"");
    assert(!lexer.reported_error);

    // A byte order mark, a `#!` first line and no-break spaces are blanks.
    assert(tokens(*lexer, "\xEF\xBB\xBFx;") == "x ;");
    assert(tokens(*lexer, "#!/usr/bin/env jai\nx;") == "x ;");
    assert(tokens(*lexer, "\xEF\xBB\xBF#!jai\ny") == "y");
    assert(tokens(*lexer, "a\xC2\xA0b\xC2\xA0") == "a b");
    assert(tokens(*lexer, "x #!") == "x # !");
    L.set_input_from_string(*lexer, "#!jai\ny");
    assert(L.peek_next_token(*lexer).l0 == 2 && L.peek_next_token(*lexer).c0 == 1);
    assert(!lexer.reported_error);

    // Every escape of a string literal is read, and a backslash at the end of a line joins the lines.
    assert(tokens(*lexer, "\"\\e\\a\\b\\f\\v\\%\\'\"") == "\"\x1B\x07\x08\x0C\x0B\x1F'\"");
    assert(tokens(*lexer, "\"ab\\\ncd\" x") == "\"abcd\" x");
    assert(!lexer.reported_error);
    assert(L.peek_next_token(*lexer).type == .END_OF_INPUT);
    L.set_input_from_string(*lexer, "\"a\\\nb\" x");
    L.eat_token(*lexer);
    assert(L.peek_next_token(*lexer).l0 == 2 && L.peek_next_token(*lexer).c0 == 4);

    // A note runs to whitespace or an unmatched closing bracket, and brackets it opens hold anything on the line.
    assert(tokens(*lexer, "f(x @hidden) {}") == "f ( x @[hidden] ) { }");
    assert(tokens(*lexer, "@a) @b] @c}") == "@[a] ) @[b] ] @[c] }");
    assert(tokens(*lexer, "@note(hello world) @b[1, 2]{3 4} x") == "@[note(hello world)] @[b[1, 2]{3 4}] x");
    assert(tokens(*lexer, "@skip_on(.MACOS, reason = \"a ) b\") @a((b c)d) x") == "@[skip_on(.MACOS, reason = \"a ) b\")] @[a((b c)d)] x");
    assert(tokens(*lexer, "@should_fail(.{x=20,) @TEXCOORD; @k=\"v\"") == "@[should_fail(.{x=20,)] @[TEXCOORD;] @[k=\"v\"]");
    assert(tokens(*lexer, "@\"two words\\n\" z") == "@[two words\n] z");
    assert(!lexer.reported_error);
    tokens(*lexer, "@a(b\nc)");
    assert(lexer.reported_error);
    tokens(*lexer, "@help\"two words\"");
    assert(lexer.reported_error);

    // A backslash inside a name is an ignored separator.
    assert(tokens(*lexer, "to\\ _pt := f(a.to\\, b);") == "to_pt COLON_EQUALS f ( a . to , b ) ;");
    assert(tokens(*lexer, "wh\\\t ile x\\") == "KEYWORD_WHILE x");
    assert(!lexer.reported_error);
    L.set_input_from_string(*lexer, "wh\\ ile");
    assert(L.peek_next_token(*lexer).type == .KEYWORD_WHILE);

    // A backtick with no name after it is an error token of its own, and what follows lexes as usual.
    assert(tokens(*lexer, "`1 x") == "ERROR 1 x");
    assert(tokens(*lexer, "`\"abc\" y") == "ERROR \"abc\" y");
    assert(tokens(*lexer, "` x") == "ERROR x");
    assert(tokens(*lexer, "`") == "ERROR");
    assert(lexer.reported_error);

    // A `0h` pattern is a float of the width its digits give: 4, 8, 16 or 32.
    assert(tokens(*lexer, "0h3c00 0hc000 0h3555 0h3f800000 0h3fff0000000000000000000000000000") == "1 -2 0.333252 1 1");
    assert(tokens(*lexer, "0hC000_8000_0000_0000_0000_0000_0000_0000") == "-3");
    assert(!lexer.reported_error);

    for string.["0h0001", "0h7c00", "0h3ff0000000000000", "0h3fff0000000000000000000000000000"] {
        L.set_input_from_string(*lexer, it);
        number := L.peek_next_token(*lexer);
        wide := it.count > 10;

        assert(((number.value_flags & .REQUIRES_FLOAT64) != 0) == wide);
        assert(((number.value_flags & .DEFAULTS_TO_FLOAT64) != 0) == wide);
        if it_index == 0 assert(number.float64_value == 1.0 / 16777216.0);
        if it_index == 1 assert(number.float64_value == 0h7ff0000000000000);
    }

    assert(!lexer.reported_error);

    // Below one, the zeros before the first other digit don't count towards what a `float32` can hold.
    for string.["0.000000001", "0.000_000_0012", "0.123456789", "0.000000000123456789", "1.000000001"] {
        L.set_input_from_string(*lexer, it);
        flags := L.peek_next_token(*lexer).value_flags;
        assert(((flags & .REQUIRES_FLOAT64) != 0) == (it_index >= 2));
    }

    // A `.` before a name, or an `e` that starts one, is not part of the number.
    assert(tokens(*lexer, "1.foo 1._x 2.0.y 1.e5") == "1 . foo 1 . _x 2 . y 1 . e5");
    assert(tokens(*lexer, "a 1else 2 1e_5 3Else") == "a 1 KEYWORD_ELSE 2 1 e_5 3 Else");
    assert(tokens(*lexer, "1. 1..2 1e5 1e-1") == "1 1 DOUBLE_DOT 2 100000 0.1");
    assert(!lexer.reported_error);

    // A bad here-string header is one error token at the `#string`, and no input is lost.
    assert(tokens(*lexer, "#string,bogus") == "ERROR bogus");
    assert(tokens(*lexer, "#string 5 abc") == "ERROR 5 abc");
    L.set_input_from_string(*lexer, "x #string 5");
    L.eat_token(*lexer);
    error := L.peek_next_token(*lexer);

    assert(error.type == .ERROR && error.l0 == 1 && error.c0 == 3);
    assert(lexer.reported_error);

    // A carriage return is never part of a here-string, except as half of the ending `,cr` asks for.
    assert(tokens(*lexer, "#string END\n a\r b\r\nEND\n") == "\" a b\n\"");
    assert(tokens(*lexer, "#string,cr END\n a\r b\r\nEND\n") == "\" a b\r\n\"");

    // Looking as far ahead as possible keeps the last token that was eaten.
    L.set_input_from_string(*lexer, "a b c d e f g h i j");
    L.eat_token(*lexer);
    assert(L.token_ahead(*lexer, 7).ident_value.name == "i");
    assert(L.get_last_token(*lexer).ident_value.name == "a");

    print("ok\n");
}

// Ours: the Jai_Lexer module agrees with jaic's own lexer on where tokens begin and end.
//= stdout
//| ok
