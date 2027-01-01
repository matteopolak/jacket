#scope_module

// Skips what may sit between `#string`, its flags and the terminator name: blanks, line ends, `//`
// comments and nested `/* */` comments.
skip_header_gap :: (lexer: *J.Lexer) {
    while true {
        c := look(lexer, 0);

        if c == #char " " || c == #char "\t" || c == #char "\r" || c == 10 {
            eat_character(lexer);
        } else if c == #char "/" && look(lexer, 1) == #char "/" {
            skip_line(lexer);
        } else if c == #char "/" && look(lexer, 1) == #char "*" {
            eat_character(lexer);
            eat_character(lexer);
            skip_block_comment(lexer);
        } else {
            break;
        }
    }
}

#scope_file
J :: #import "Jai_Lexer";
Basic :: #import "Basic";
