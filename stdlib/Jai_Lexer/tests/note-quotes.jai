// Ours: quoted text in a note reads as in a string literal, so an escaped quote does not close it.
#import "Basic";
L :: #import "Jai_Lexer";

lexer: L.Lexer;

note :: (source: string) -> string {
    L.set_input_from_string(*lexer, source);
    token := L.token_ahead(*lexer, 0);

    assert(token.type == .NOTE && !lexer.reported_error, "% is a note", source);
    assert(L.token_ahead(*lexer, 1).type == .IDENT, "a name follows %", source);

    return token.string_value;
}

refused :: (source: string) -> bool {
    L.set_input_from_string(*lexer, source);
    L.token_ahead(*lexer, 0);

    return lexer.reported_error;
}

main :: () {
    for string.["J(r=\"q\\\"c\")", "J(r=\"q\\\"c d\")", "J(r=\"a\\\\\")", "J(r=\"\\\") ] }\")", "J(r=\"( \\\" [\")", "k=\"a\\\"b\"", "path=a\\b", "k=\"a)b\""] {
        assert(note(tprint("@% x", it)) == it, "%", it);
    }

    assert(refused("@k=\"a\\\""));
    assert(refused("@J(r=\"a\\\")"));
    assert(refused("@help\"two words\""));
    assert(refused("@J(r=\"a\nb\")"));

    print("ok\n");
}

//= stdout
//| ok
