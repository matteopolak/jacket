#scope_module

Operator :: enum u8 {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

Token_Kind :: enum {
    END;
    NUMBER;
    NAME;
    HISTORY;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    COMMA;
    UNKNOWN;
}

Token :: struct {
    kind: Token_Kind;
    union {
        value: float64; // when kind is NUMBER or HISTORY
        op: Operator; // when kind is OPERATOR
    }
    text: string; // a view into the input line
}

// Splits a line into tokens. The last one is always END.
tokenize :: (source: string) -> [..] Token {
    tokens: [..] Token;
    pos := 0;

    while true {
        while pos < source.count && source[pos] == #char " " pos += 1;

        token: Token;
        start := pos;

        if pos == source.count {
            token.kind = .END;
        } else if is_digit(source[pos]) {
            token.kind = .NUMBER;
            value, _, rest := string_to_float64(advance(source, pos));
            token.value = value;
            pos = source.count - rest.count;
        } else if is_alpha(source[pos]) {
            token.kind = .NAME;
            while pos < source.count && is_alnum(source[pos]) pos += 1;
        } else if source[pos] == #char "$" {
            token.kind = .HISTORY;
            number, found, rest := string_to_int(advance(source, pos + 1));
            if found {
                token.value = xx number;
                pos = source.count - rest.count;
            } else {
                token.kind = .UNKNOWN;
                pos += 1;
            }
        } else {
            c := source[pos];
            pos += 1;

            if c == {
                case #char "+"; token = .{ kind = .OPERATOR, op = .ADD };
                case #char "-"; token = .{ kind = .OPERATOR, op = .SUBTRACT };
                case #char "x"; #through;
                case #char "*"; token = .{ kind = .OPERATOR, op = .MULTIPLY };
                case #char "/"; token = .{ kind = .OPERATOR, op = .DIVIDE };
                case #char "^"; token = .{ kind = .OPERATOR, op = .POWER };
                case #char ","; token.kind = .COMMA;
                case #char "("; token.kind = .LEFT_PAREN;
                case #char ")"; token.kind = .RIGHT_PAREN;
                case; token.kind = .UNKNOWN;
            }
        }

        token.text = string.{ pos - start, source.data + start };
        array_add(*tokens, token);
        if token.kind == .END break;
    }

    return tokens;
}
