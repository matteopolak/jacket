#scope_module

FLOAT32_MAX_EXPONENT :: 127;
FLOAT32_MIN_EXPONENT :: -126;

// The number of tokens a lexer can hold at once, which bounds how far ahead [token_ahead] can look.
TOKEN_WINDOW :: 8;

// The longest identifier, in bytes.
IDENT_LENGTH_LIMIT :: 255;

// A string that lives in a lexer's pool of identifier names, and so lasts as long as the lexer's input is kept.
Pooled_String :: #type,isa string;

// Copies `name` into the lexer's atom pool and makes it the token's identifier. Returns the copy,
// or "" with the token marked `.ERROR` when the pool is out of memory.
intern_name :: (lexer: *J.Lexer, name: string, token_to_fill: *J.Token) -> J.Pooled_String {
    if !lexer.atom_pool.block_allocator.proc P.set_allocators(*lexer.atom_pool, context.allocator);

    data := cast(*u8) P.get(*lexer.atom_pool, name.count + 1);
    if !data {
        report_parse_error(lexer, "out of memory while copying an identifier");
        token_to_fill.type = .ERROR;
        return "";
    }

    for c, i: name data[i] = c;

    data[name.count] = 0;
    atom := cast(J.Pooled_String) string.{ name.count, data };

    token_to_fill.ident_value.name = atom;
    token_to_fill.ident_value.hash = 0; // The public contract leaves this hash unspecified.

    return atom;
}

// Skips spaces, control bytes and comments, then lexes the next token. At the end of the input it
// returns an `.END_OF_INPUT` token.
scan_next_token :: (lexer: *J.Lexer) -> *J.Token {
    if lexer.input_cursor == 0 skip_file_prologue(lexer);

    while true {
        c := look(lexer, 0);
        if c >= 0 && c <= 32 {
            eat_character(lexer);
            continue;
        }

        if no_break_space_at(lexer, 0) {
            eat_characters(lexer, 2);
            continue;
        }

        if c == #char "/" && look(lexer, 1) == #char "/" {
            skip_line(lexer);
            continue;
        }

        if c == #char "/" && look(lexer, 1) == #char "*" {
            eat_characters(lexer, 2);
            skip_block_comment(lexer);
            continue;
        }

        break;
    }

    c := look(lexer, 0);
    if c < 0 {
        result := claim_token_slot(lexer);
        result.type = .END_OF_INPUT;
        close_token_span(lexer, result);
        lexer.eof_token = result.*;

        return result;
    }

    if lexer.current_line_number != lexer.previous_token_line_number {
        lexer.nonblank_lines_processed += 1;
        lexer.previous_token_line_number = lexer.current_line_number;
    }

    if name_opens(lexer, 0) return scan_word(lexer);
    if opens_number(c) || (c == #char "." && opens_number(look(lexer, 1))) return scan_number(lexer);
    if c == #char "\"" return scan_string(lexer);
    if c == 64 return scan_note(lexer);

    if c == #char "`" {
        line := lexer.current_line_number;
        column := lexer.current_character_index;

        eat_character(lexer);

        if name_opens(lexer, 0) {
            result := scan_word(lexer);
            result.ident_is_backticked = true;
            result.l0 = line;
            result.c0 = column;

            return result;
        }

        report_parse_error(lexer, "backtick requires an identifier");
        result := claim_token_slot(lexer);
        result.type = .ERROR;
        result.l0 = line;
        result.c0 = column;
        close_token_span(lexer, result);

        return result;
    }

    if c == #char "#" && matches_text(lexer, "#string") && !name_continues(lexer, 7) {
        line := lexer.current_line_number;
        column := lexer.current_character_index;

        eat_characters(lexer, 7);

        token := scan_heredoc(lexer);
        if token {
            token.l0 = line;
            token.c0 = column;
            return token;
        }

        result := claim_token_slot(lexer);
        result.type = .ERROR;
        result.l0 = line;
        result.c0 = column;
        close_token_span(lexer, result);

        return result;
    }

    token_type, width := punctuation(lexer);
    result := claim_token_slot(lexer);
    result.type = token_type;
    eat_characters(lexer, width);

    close_token_span(lexer, result);

    return result;
}

// Skips a byte order mark and a `#!` line at the start of the input.
skip_file_prologue :: (lexer: *J.Lexer) {
    if matches_text(lexer, "\xEF\xBB\xBF") eat_characters(lexer, 3);
    if matches_text(lexer, "#!") skip_line(lexer);
}

// Consumes `count` characters.
eat_characters :: (lexer: *J.Lexer, count: s64) {
    for 1..count eat_character(lexer);
}

// Returns whether the input is at `0` followed by `letter` in either case, as in `0x`.
has_radix_prefix :: (lexer: *J.Lexer, letter: u8) -> bool {
    next := look(lexer, 1);
    return look(lexer, 0) == #char "0" && (next == letter || next == letter - 32);
}

// Returns whether `c` can continue an identifier: a letter, digit, `_` or non-ASCII byte.
in_identifier_body :: (c: s32) -> bool {
    return c >= 0 && c <= 255 && (opens_identifier(cast(u8) c) || (c >= #char "0" && c <= #char "9"));
}

// Returns whether an identifier can start `ahead` bytes from here. A no-break space cannot start one.
name_opens :: (lexer: *J.Lexer, ahead: s64) -> bool {
    c := look(lexer, ahead);
    return c >= 0 && opens_identifier(cast(u8) c) && !no_break_space_at(lexer, ahead);
}

// Returns whether the byte `ahead` bytes from here continues an identifier.
name_continues :: (lexer: *J.Lexer, ahead: s64) -> bool {
    return in_identifier_body(look(lexer, ahead)) && !no_break_space_at(lexer, ahead);
}

// Returns whether U+00A0 is `ahead` bytes from here.
no_break_space_at :: (lexer: *J.Lexer, ahead: s64) -> bool {
    return look(lexer, ahead) == 0xc2 && look(lexer, ahead + 1) == 0xa0;
}

// Returns the number of newlines in a string token's value, or 0 for a token that isn't a string.
heredoc_line_count :: (lexer: *J.Lexer, token: *J.Token) -> s64 {
    if !token || token.type != .STRING return 0;
    lines: s64;
    for c: token.string_value if c == 10 lines += 1;
    return lines;
}

// Consumes the rest of a block comment whose `/*` was already consumed, counting nested ones.
skip_block_comment :: (lexer: *J.Lexer) {
    // Entry is just after the opening /*. Jai block comments nest.
    depth: s64 = 1;

    while lexer.input_cursor < lexer.input.count {
        if look(lexer, 0) == #char "/" && look(lexer, 1) == #char "*" {
            eat_characters(lexer, 2);
            depth += 1;
        } else if look(lexer, 0) == #char "*" && look(lexer, 1) == #char "/" {
            eat_characters(lexer, 2);
            depth -= 1;
            if depth == 0 return;
        } else eat_character(lexer);
    }

    report_parse_error(lexer, "unterminated block comment");
}

// Consumes input up to, not including, the next newline.
skip_line :: (lexer: *J.Lexer) {
    while peek_next_character(lexer) >= 0 && peek_next_character(lexer) != 10 eat_character(lexer);
}

// Consumes one decimal digit of a `\d` escape and returns its value. Reports a parse error and
// returns -1 when the next byte isn't one.
read_decimal_escape :: (lexer: *J.Lexer) -> s32 {
    c := peek_next_character(lexer);
    if c < #char "0" || c > #char "9" {
        report_parse_error(lexer, "\\d escape requires three decimal digits");
        return -1;
    }

    eat_character(lexer);

    return cast(s32) (c - #char "0");
}

// Consumes one hexadecimal digit of a `\x`, `\u` or `\U` escape and returns its value. Reports a
// parse error and returns `success = false` when the next byte isn't one.
read_hex_escape :: (lexer: *J.Lexer, type: J.Hex_Digit_Type) -> (value: u8, success: bool) {
    c := peek_next_character(lexer);
    value: s16 = -1;

    if c >= #char "0" && c <= #char "9" value = c - #char "0";
    else if c >= #char "A" && c <= #char "F" value = c - #char "A" + 10;
    else if c >= #char "a" && c <= #char "f" value = c - #char "a" + 10;

    if value < 0 {
        if type == .ASCII_8_BIT report_parse_error(lexer, "\\x escape requires two hexadecimal digits");
        else if type == .UNICODE_16 report_parse_error(lexer, "\\u escape requires four hexadecimal digits");
        else report_parse_error(lexer, "\\U escape requires eight hexadecimal digits");
        return 0, false;
    }

    eat_character(lexer);

    return cast(u8) value, true;
}

// Takes the next free slot in the lexer's ring of tokens, cleared and starting at the current
// position. Fails an `assert` when `TOKEN_WINDOW` tokens are already queued.
claim_token_slot :: (lexer: *J.Lexer) -> *J.Token {
    Basic.assert(lexer.num_incoming_tokens < J.TOKEN_WINDOW, "lexer lookahead exceeds its public token capacity");
    index := (lexer.token_array_cursor + lexer.num_incoming_tokens) % lexer.tokens.count;
    token := *lexer.tokens[index];
    token.* = .{};
    token.l0 = lexer.current_line_number;
    token.c0 = lexer.current_character_index;
    lexer.num_incoming_tokens += 1;

    return token;
}

// Returns whether `value` is a normal number whose exponent is outside the range of `float32`.
// Zero, subnormals, infinities and NaN give false.
exponent_overflows_float32 :: inline (value: float64) -> bool {
    encoded := ((cast,force(u64) value) >> 52) & 0x7ff;
    if encoded == 0 || encoded == 0x7ff return false;
    exponent := (cast(s64) encoded) - 1023;
    return exponent > FLOAT32_MAX_EXPONENT || exponent < FLOAT32_MIN_EXPONENT;
}

// Lexes a `0h` float given by its bits: 4 hex digits are `float16` bits, 8 `float32`, 16 `float64`
// and 32 `float128`. Any other count is a parse error.
scan_hex_float :: (lexer: *J.Lexer, result: *J.Token) -> *J.Token #no_aoc {
    if has_radix_prefix(lexer, #char "h") eat_characters(lexer, 2);

    high, bits: u64;
    count: s64 = 0;

    while true {
        c := look(lexer, 0);
        if c == #char "_" {
            eat_character(lexer);
            continue;
        }

        digit := hex_value(c);
        if digit < 0 break;

        high = (high << 4) | (bits >> 60);
        bits = (bits << 4) | cast(u64) digit;
        count += 1;
        eat_character(lexer);
    }

    result.type = .NUMBER;
    result.value_flags = .NUMBER | .HEX | .FLOAT;
    if count != 4 && count != 8 && count != 16 && count != 32 report_parse_error(lexer, "0h float bit patterns require 4, 8, 16 or 32 digits");

    if count <= 4 result.float64_value = half_to_float64(cast(u16) bits);
    else if count <= 8 result.float64_value = cast(float64) cast,force(float32) cast(u32) bits;
    else {
        if count <= 16 result.float64_value = cast,force(float64) bits;
        else result.float64_value = quad_to_float64(high, bits);
        result.value_flags |= .DEFAULTS_TO_FLOAT64 | .REQUIRES_FLOAT64;
    }

    close_token_span(lexer, result);

    return result;
}

// The value of the `float16` with bits `bits`.
half_to_float64 :: (bits: u16) -> float64 {
    sign := ((cast(u64) bits) >> 15) << 63;
    exponent := ((cast(u64) bits) >> 10) & 0x1f;
    fraction := cast(u64) bits & 0x3ff;

    if exponent == 0 {
        // Subnormal: a whole number of 2^-24.
        magnitude := cast(float64) fraction * 0h3e70000000000000;
        return cast,force(float64) (sign | cast,force(u64) magnitude);
    }

    rebased := exponent - 15 + 1023;
    if exponent == 0x1f rebased = 0x7ff;

    return cast,force(float64) (sign | (rebased << 52) | (fraction << 42));
}

// The `float64` nearest to the `float128` whose bits are `high` then `low`, to within a rounding.
quad_to_float64 :: (high: u64, low: u64) -> float64 {
    sign := high & 0x8000000000000000;
    exponent := cast(s64) ((high >> 48) & 0x7fff);
    fraction := cast(float64) (high & 0xffffffffffff) * 0h3cf0000000000000 + cast(float64) low * 0h38f0000000000000;

    // Zero and the `float128` subnormals are far below the smallest `float64`.
    magnitude: float64 = 0;

    if exponent == 0x7fff {
        magnitude = ifx fraction == 0 then 0h7ff0000000000000 else 0h7ff8000000000000;
    } else if exponent - 16383 > 1023 {
        magnitude = 0h7ff0000000000000;
    } else if exponent - 16383 >= -1022 {
        power := cast(u64) (exponent - 16383 + 1023) << 52;
        magnitude = (1.0 + fraction) * cast,force(float64) power;
    } else if exponent - 16383 >= -1076 {
        // A `float64` subnormal, scaled in two steps so that each power of two is a normal number.
        power := cast(u64) (exponent - 16383 + 1023 + 1022) << 52;
        magnitude = (1.0 + fraction) * cast,force(float64) power * 0h0010000000000000;
    }

    return cast,force(float64) (sign | cast,force(u64) magnitude);
}

// Lexes an identifier, giving keywords their own token type.
scan_word :: (lexer: *J.Lexer) -> *J.Token {
    result := claim_token_slot(lexer);
    result.type = .IDENT;
    read_identifier(lexer, result);
    check_for_keyword(result);

    return result;
}

// Lexes a note such as `@Cold`; the token's `string_value` holds the text after `@`.
scan_note :: (lexer: *J.Lexer) -> *J.Token {
    result := claim_token_slot(lexer);
    result.type = .NOTE;
    if look(lexer, 0) == 64 eat_character(lexer);

    result.string_value = read_note_text(lexer);
    close_token_span(lexer, result);

    return result;
}

// Returns whether the input is at a number's decimal point: a `.` that starts neither `..` nor a
// member access such as `1.foo`.
ends_in_point :: (lexer: *J.Lexer) -> bool {
    return look(lexer, 0) == #char "." && look(lexer, 1) != #char "." && !name_opens(lexer, 1);
}

// Lexes a decimal, `0x` hexadecimal, `0b` binary or `0h` float literal.
scan_number :: (lexer: *J.Lexer) -> *J.Token #no_aoc {
    result := claim_token_slot(lexer);
    result.type = .NUMBER;
    result.value_flags = .NUMBER;
    start := lexer.input_cursor;

    if has_radix_prefix(lexer, #char "h") return scan_hex_float(lexer, result);

    base: u64 = 10;

    if has_radix_prefix(lexer, #char "x") {
        base = 16;
        result.value_flags |= .HEX;
        eat_characters(lexer, 2);
    } else if has_radix_prefix(lexer, #char "b") {
        base = 2;
        result.value_flags |= .BINARY;
        eat_characters(lexer, 2);
    }

    if base != 10 {
        count: s64 = 0;
        value: u64;
        overflow := false;

        while true {
            c := look(lexer, 0);
            if c == #char "_" {
                eat_character(lexer);
                continue;
            }

            digit := hex_value(c);
            if digit < 0 || cast(u64) digit >= base {
                if base == 2 && opens_number(c) report_parse_error(lexer, "invalid binary digit");
                break;
            }

            if value > (0xffffffffffffffff - cast(u64) digit) / base overflow = true;

            value = value * base + cast(u64) digit;
            count += 1;
            eat_character(lexer);
        }

        if count == 0 report_parse_error(lexer, "numeric prefix requires digits");

        if overflow {
            result.value_flags |= .OVERFLOWED;
            report_parse_error(lexer, "integer literal overflow");
        }

        result.integer_value = value;
        close_token_span(lexer, result);

        return result;
    }

    floating := false;
    fraction_start: s64 = -1;
    fraction_last_nonzero: s64 = -1;
    fraction_count: s64 = 0;
    leading_zeros: s64 = 0;

    while opens_number(look(lexer, 0)) || look(lexer, 0) == #char "_" eat_character(lexer);

    if ends_in_point(lexer) {
        floating = true;
        eat_character(lexer);
        fraction_start = lexer.input_cursor;

        while opens_number(look(lexer, 0)) || look(lexer, 0) == #char "_" {
            if look(lexer, 0) != #char "_" {
                fraction_count += 1;
                if look(lexer, 0) != #char "0" fraction_last_nonzero = fraction_count;
                else if fraction_last_nonzero < 0 leading_zeros += 1;
            }

            eat_character(lexer);
        }

        if ends_in_point(lexer) {
            eat_character(lexer);
            report_parse_error(lexer, "number has a second decimal point");
        }
    }

    // An `e` that starts a name, as in `1else`, is not an exponent.
    if (look(lexer, 0) == #char "e" || look(lexer, 0) == #char "E") && (opens_number(look(lexer, 1)) || !name_continues(lexer, 1)) {
        floating = true;
        eat_character(lexer);
        if look(lexer, 0) == #char "+" || look(lexer, 0) == #char "-" eat_character(lexer);

        count: s64 = 0;

        while opens_number(look(lexer, 0)) || look(lexer, 0) == #char "_" {
            if look(lexer, 0) != #char "_" count += 1;
            eat_character(lexer);
        }

        if count == 0 report_parse_error(lexer, "exponent requires decimal digits");
    }

    builder: Basic.String_Builder;

    Basic.init_string_builder(*builder);
    for i: start..lexer.input_cursor - 1 if lexer.input[i] != #char "_" Basic.append(*builder, lexer.input[i]);

    spelling := Basic.builder_to_string(*builder);

    defer Basic.free(spelling);
    defer Basic.free_buffers(*builder);

    if floating {
        value, success := Basic.string_to_float64(spelling);
        if !success report_parse_error(lexer, "malformed floating literal");

        result.float64_value = value;
        result.value_flags |= .FLOAT;
        // Below one, the zeros before the first other digit don't count.
        digits := fraction_last_nonzero;
        below_one := true;

        for c: spelling {
            if c == #char "." || c == #char "e" || c == #char "E" break;
            if c != #char "0" below_one = false;
        }

        if below_one digits -= leading_zeros;

        precise := digits > 8;
        if precise result.value_flags |= .REQUIRES_FLOAT64_DUE_TO_SIGNIFICANT_DIGITS;
        if precise || exponent_overflows_float32(value) result.value_flags |= .REQUIRES_FLOAT64;
        else if digits >= 8 result.value_flags |= .DEFAULTS_TO_FLOAT64;
    } else {
        value: u64;
        overflow := false;

        for c: spelling {
            digit := cast(u64) (c - #char "0");
            if value > (0xffffffffffffffff - digit) / 10 overflow = true;
            value = value * 10 + digit;
        }

        result.integer_value = value;

        if overflow {
            result.value_flags |= .OVERFLOWED;
            report_parse_error(lexer, "integer literal overflow");
        }
    }

    close_token_span(lexer, result);

    return result;
}

// Lexes a `"..."` string literal and stores its value, escapes decoded, in `string_value`,
// allocated with `context.allocator`. Reports a parse error when it isn't closed.
scan_string :: (lexer: *J.Lexer) -> *J.Token {
    result := claim_token_slot(lexer);
    result.type = .STRING;
    eat_character(lexer);
    result.string_value = read_string_body(lexer);
    close_token_span(lexer, result);

    return result;
}

// Consumes a string literal from just after its opening quote and returns its value, escapes
// decoded, allocated with `context.allocator`. Reports a parse error when it isn't closed.
read_string_body :: (lexer: *J.Lexer) -> string {
    builder: Basic.String_Builder;

    Basic.init_string_builder(*builder);
    closed := false;

    while look(lexer, 0) >= 0 {
        c := look(lexer, 0);

        eat_character(lexer);

        if c == #char "\"" {
            closed = true;
            break;
        }

        if c != #char "\\" {
            Basic.append(*builder, cast(u8) c);
            continue;
        }

        c = look(lexer, 0);
        if c < 0 break;

        eat_character(lexer);

        if c == #char "n" Basic.append(*builder, cast(u8) 10);
        else if c == #char "r" Basic.append(*builder, cast(u8) 13);
        else if c == #char "t" Basic.append(*builder, cast(u8) 9);
        else if c == #char "0" Basic.append(*builder, cast(u8) 0);
        else if c == #char "e" Basic.append(*builder, cast(u8) 0x1b);
        else if c == #char "a" Basic.append(*builder, cast(u8) 0x07);
        else if c == #char "b" Basic.append(*builder, cast(u8) 0x08);
        else if c == #char "f" Basic.append(*builder, cast(u8) 0x0c);
        else if c == #char "v" Basic.append(*builder, cast(u8) 0x0b);
        else if c == #char "%" Basic.append(*builder, cast(u8) 0x1f);
        else if c == #char "\\" || c == #char "\"" || c == #char "'" Basic.append(*builder, cast(u8) c);
        else if c == 10 {
            // A backslash at the end of a line joins it to the next.
        } else if c == #char "x" || c == #char "u" || c == #char "U" {
            digits: s64 = 2;
            kind := J.Hex_Digit_Type.ASCII_8_BIT;

            if c == #char "u" {
                digits = 4;
                kind = .UNICODE_16;
            }

            if c == #char "U" {
                digits = 8;
                kind = .UNICODE_32;
            }

            value: u32;
            valid := true;

            for 0..digits - 1 {
                digit, ok := read_hex_escape(lexer, kind);
                if !ok {
                    valid = false;
                    break;
                }

                value = (value << 4) | cast(u32) digit;
            }

            if valid {
                if c == #char "x" Basic.append(*builder, cast(u8) value);
                else append_unicode(lexer, *builder, value);
            }
        } else if c == 100 {
            value: s32;
            valid := true;

            for 0..2 {
                digit := read_decimal_escape(lexer);
                if digit < 0 {
                    valid = false;
                    break;
                }

                value = value * 10 + digit;
            }

            if valid && value <= 255 Basic.append(*builder, cast(u8) value);
            else if valid report_parse_error(lexer, "decimal escape exceeds one byte");
        } else {
            report_parse_error(lexer, "unknown string escape");
            Basic.append(*builder, cast(u8) c);
        }
    }

    if !closed report_parse_error(lexer, "unterminated string literal");

    value := Basic.builder_to_string(*builder);

    Basic.free_buffers(*builder);

    return value;
}

// Reads the flags (`,cr`, `,\%`) and the terminator name, which may sit on later lines after
// comments, then the body up to the first line that starts with the name. Text may follow the name
// on that line; it is left for the next token.
scan_heredoc :: (lexer: *J.Lexer) -> *J.Token {
    line := lexer.current_line_number;
    column := lexer.current_character_index;

    cr, escape_percent := false, false;

    while true {
        skip_header_gap(lexer);
        if look(lexer, 0) != #char "," break;

        eat_character(lexer);
        skip_header_gap(lexer);

        if look(lexer, 0) == #char "\\" {
            eat_character(lexer);
            if look(lexer, 0) == #char "%" escape_percent = true;
            if look(lexer, 0) >= 0 eat_character(lexer);
        } else if matches_text(lexer, "cr") && !name_continues(lexer, 2) {
            eat_character(lexer);
            eat_character(lexer);
            cr = true;
        } else {
            report_parse_error(lexer, "unknown here-string modifier");
            return null;
        }
    }

    if !name_opens(lexer, 0) {
        report_parse_error(lexer, "here-string requires a terminator identifier");
        return null;
    }

    ident_start := lexer.input_cursor;

    while name_continues(lexer, 0) eat_character(lexer);

    delimiter := string.{ lexer.input_cursor - ident_start, lexer.input.data + ident_start };

    while look(lexer, 0) == #char " " || look(lexer, 0) == #char "\t" || look(lexer, 0) == #char "\r" eat_character(lexer);

    if look(lexer, 0) != 10 {
        report_parse_error(lexer, "here-string header has non-whitespace or no content line");
        return null;
    }

    eat_character(lexer);
    start := lexer.input_cursor;

    while look(lexer, 0) >= 0 {
        line_start := lexer.input_cursor;

        while look(lexer, 0) == #char " " || look(lexer, 0) == #char "\t" eat_character(lexer);

        if matches_text(lexer, delimiter) && !name_continues(lexer, delimiter.count) {
            content := string.{ line_start - start, lexer.input.data + start };

            for 1..delimiter.count eat_character(lexer);

            builder: Basic.String_Builder;

            Basic.init_string_builder(*builder);

            skip := false;

            for c, i: content {
                if skip {
                    skip = false;
                    continue;
                }

                if escape_percent && c == #char "\\" && i + 1 < content.count && content[i + 1] == #char "%" {
                    Basic.append(*builder, cast(u8) 0x1f);
                    skip = true;
                    continue;
                }

                if c == #char "\r" continue;
                if c == 10 && cr Basic.append(*builder, cast(u8) 13);

                Basic.append(*builder, c);
            }

            result := claim_token_slot(lexer);
            result.type = .STRING;
            result.value_flags = .HERE_STRING;
            result.l0 = line;
            result.c0 = column;
            result.string_value = Basic.builder_to_string(*builder);
            Basic.free_buffers(*builder);
            close_token_span(lexer, result);

            return result;
        }

        skip_line(lexer);
        if look(lexer, 0) == 10 eat_character(lexer);
    }

    report_parse_error(lexer, "unterminated here-string");

    return null;
}

// Consumes an identifier, stores its name in `result` and returns the name, which lives in the
// lexer's atom pool. A backslash, with any blanks after it, joins what follows to the name. Reports
// a parse error when it is longer than `IDENT_LENGTH_LIMIT`.
read_identifier :: (lexer: *J.Lexer, result: *J.Token) -> string {
    joined: Basic.String_Builder;

    defer Basic.free_buffers(*joined);

    start := lexer.input_cursor;

    while name_continues(lexer, 0) eat_character(lexer);

    text := string.{ lexer.input_cursor - start, lexer.input.data + start };
    separated := false;

    while look(lexer, 0) == #char "\\" {
        if !separated Basic.append(*joined, text);

        separated = true;

        eat_character(lexer);

        while look(lexer, 0) == #char " " || look(lexer, 0) == #char "\t" eat_character(lexer);

        part := lexer.input_cursor;

        while name_continues(lexer, 0) eat_character(lexer);

        if part == lexer.input_cursor break;

        Basic.append(*joined, string.{ lexer.input_cursor - part, lexer.input.data + part });
    }

    if separated text = Basic.builder_to_string(*joined);

    defer if separated Basic.free(text);

    if text.count > J.IDENT_LENGTH_LIMIT report_parse_error(lexer, "identifier exceeds maximum length");

    name := intern_name(lexer, text, result);

    close_token_span(lexer, result);

    return name;
}

// Consumes a note's text and returns a copy of it, allocated with `context.allocator`. The text
// stops at a space, a control byte or a `)`, `]` or `}` that closes nothing it opened; inside its
// own brackets it runs on to the end of the line. A note that starts with `"` is read as a string.
read_note_text :: (lexer: *J.Lexer) -> string {
    if look(lexer, 0) == #char "\"" {
        eat_character(lexer);
        return read_string_body(lexer);
    }

    start := lexer.input_cursor;
    open: [..] u8;

    defer Basic.array_free(open);
    unclosed_quote := false;

    while look(lexer, 0) >= 0 {
        c := look(lexer, 0);

        if open.count == 0 {
            if c <= 32 || c == #char ")" || c == #char "]" || c == #char "}" break;
        } else if c == 10 break;

        if c == #char "(" Basic.array_add(*open, cast(u8) #char ")");
        else if c == #char "[" Basic.array_add(*open, cast(u8) #char "]");
        else if c == #char "{" Basic.array_add(*open, cast(u8) #char "}");
        else if c == #char ")" || c == #char "]" || c == #char "}" {
            // Closes the innermost group of its kind and any opened inside that one.
            for < open if it == c {
                open.count = it_index;
                break;
            }
        } else if c == #char "\"" {
            if !skip_note_quote(lexer, open.count > 0) {
                unclosed_quote = true;
                break;
            }

            continue;
        }

        eat_character(lexer);
    }

    if unclosed_quote && open.count report_parse_error(lexer, "a quote in a note is not closed on its line");
    else if unclosed_quote report_parse_error(lexer, "a quote in a note is not closed before the next whitespace");
    else if open.count report_parse_error(lexer, "a note's bracket is not closed on its line");

    return Basic.copy_string(.{ lexer.input_cursor - start, lexer.input.data + start });
}

// Eats a note's quoted text from its opening `"`, as a string literal is read: a backslash keeps the
// byte after it from closing the text. Whitespace ends a note outside brackets, and a line end
// inside them; returns false if the text meets one, or the end, before it is closed.
skip_note_quote :: (lexer: *J.Lexer, grouped: bool) -> bool {
    eat_character(lexer);
    escaped := false;

    while look(lexer, 0) >= 0 {
        c := look(lexer, 0);

        if c == 10 || (!grouped && c <= 32) return false;

        eat_character(lexer);

        if escaped escaped = false;
        else if c == #char "\\" escaped = true;
        else if c == #char "\"" return true;
    }

    return false;
}

// Returns the token `lookahead_index` places ahead without consuming it; 0 is the next token. The index must be below `TOKEN_WINDOW`, and the pointer stays valid until you eat past it.
token_ahead :: (lexer: *J.Lexer, lookahead_index: s32) -> *J.Token {
    Basic.assert(lookahead_index >= 0 && lookahead_index < J.TOKEN_WINDOW, "invalid lexer lookahead index");
    wanted := lookahead_index + 1;
    while lexer.num_incoming_tokens < wanted scan_next_token(lexer);

    slot := (lexer.token_array_cursor + lookahead_index) % lexer.tokens.count;

    return *lexer.tokens[slot];
}

// Prints a note at the lexer's current position, formatted like `print`, to standard error.
// Unlike [report_parse_error], it doesn't mark the lexer as having failed.
note_at_cursor :: (lexer: *J.Lexer, format: string, arguments: ..Any) {
    diagnostic(lexer.current_line_number, lexer.current_character_index, format, ..arguments);
}

// Sets the token's end line and column to the lexer's position. A null token is ignored.
close_token_span :: (lexer: *J.Lexer, token: *J.Token) {
    if !token return;
    token.l1 = lexer.current_line_number;
    token.c1 = lexer.current_character_index;
}

// True for a byte that can begin an identifier: a letter, `_` or any byte of a non-ASCII character.
opens_identifier :: inline (c: u8) -> bool {
    if c == #char "_" || c >= 0x80 return true;
    lowered := c | 0x20;
    return lowered >= #char "a" && lowered <= #char "z";
}

// Returns whether `c` is a decimal digit.
opens_number :: (c: s32) -> bool {
    return c >= #char "0" && c <= #char "9";
}

// Steps back one byte. Rescans the input from the start to recompute the line and column, so it
// takes time linear in the position.
step_back_one_byte :: (lexer: *J.Lexer) {
    if lexer.input_cursor <= 0 return;

    desired := lexer.input_cursor - 1;

    lexer.input_cursor = 0;
    lexer.current_line_number = 1;
    lexer.current_character_index = 1;
    lexer.total_lines_processed = 0;
    while lexer.input_cursor < desired eat_character(lexer);
}

#scope_file
J :: #import "Jai_Lexer";
Basic :: #import "Basic";
P :: #import "Pool";
