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

append_unicode :: (lexer: *J.Lexer, builder: *Basic.String_Builder, value: u32) {
    if value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff) {
        report_parse_error(lexer, "invalid Unicode scalar in string escape");
        return;
    }

    if value < 0x80 Basic.append(builder, cast(u8) value);
    else if value < 0x800 {
        Basic.append(builder, cast(u8) (0xc0 | (value >> 6)));
        Basic.append(builder, cast(u8) (0x80 | (value & 0x3f)));
    } else if value < 0x10000 {
        Basic.append(builder, cast(u8) (0xe0 | (value >> 12)));
        Basic.append(builder, cast(u8) (0x80 | ((value >> 6) & 0x3f)));
        Basic.append(builder, cast(u8) (0x80 | (value & 0x3f)));
    } else {
        Basic.append(builder, cast(u8) (0xf0 | (value >> 18)));
        Basic.append(builder, cast(u8) (0x80 | ((value >> 12) & 0x3f)));
        Basic.append(builder, cast(u8) (0x80 | ((value >> 6) & 0x3f)));
        Basic.append(builder, cast(u8) (0x80 | (value & 0x3f)));
    }
}

#scope_file
J :: #import "Jai_Lexer";
Basic :: #import "Basic";
