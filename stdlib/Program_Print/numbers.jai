#scope_module
// Canonical spelling preserves lexer precision metadata, not just rounded output.
hex_bits :: (builder: *Basic.String_Builder, bits: u64, count: int) {
    digits :: "0123456789abcdef";
    Basic.append(builder, "0h");
    for i: 0..count - 1 Basic.append(builder, digits[(bits >> ((count - 1 - i) * 4)) & 15]);
}

floating :: (builder: *Basic.String_Builder, literal: *C.Code_Literal) -> bool {
    Basic.assert(literal.value_type == .NUMBER);

    value := literal._float64;

    if literal.value_flags & .HEX {
        bits64 := literal._u64;

        if literal.value_flags & .MINUS_SIGN {
            Basic.append(builder, "-");
            value = -value;
            bits64 ^= 0x8000_0000_0000_0000;
        }

        if literal.value_flags & .DEFAULTS_TO_FLOAT64 hex_bits(builder, bits64, 16);
        else {
            narrow := cast,no_check(float32) value;
            wide := cast(float64) narrow;

            if (cast(*u64) *wide).* != (cast(*u64) *value).* return false;

            bits := (cast(*u32) *narrow).*;

            hex_bits(builder, cast(u64) bits, 8);
        }

        return true;
    }

    format := Basic.formatFloat(value, trailing_width = 16, mode = .SCIENTIFIC, zero_removal = .NO);
    text := Basic.sprint("%", format);

    defer Basic.free(text);
    // Nonfinite decimal values come from overflow, rather than a fabricated result.
    if value != value return false;

    // jailint: allow(float_equality): only infinity doubles to itself
    if value != 0 && value == value * 2 {
        if value < 0 Basic.append(builder, "-");
        if literal.value_flags & .REQUIRES_FLOAT64 Basic.append(builder, "1.000000001e999");
        else Basic.append(builder, "1.0e999");
        return true;
    }

    // A literal that `float32` can hold is written as a person would, with the fewest digits that read back as it.
    if !(literal.value_flags & .REQUIRES_FLOAT64) && value != 0 {
        shortest(builder, value);
        return true;
    }

    coefficient: [64] u8;
    count, fraction, exponent: int;
    after_point, negative_exponent: bool;
    i: int;

    if text.count && text[0] == #char "-" {
        Basic.append(builder, "-");
        i = 1;
    }

    while i < text.count && text[i] != #char "e" && text[i] != #char "E" {
        c := text[i];

        i += 1;

        if c == #char "." {
            after_point = true;
            continue;
        }

        if c < #char "0" || c > #char "9" || count == coefficient.count return false;

        coefficient[count] = c;
        count += 1;
        if after_point fraction += 1;
    }

    if i < text.count {
        i += 1;
        if i < text.count && (text[i] == #char "-" || text[i] == #char "+") {
            negative_exponent = text[i] == #char "-";
            i += 1;
        }

        while i < text.count {
            c := text[i];
            if c < #char "0" || c > #char "9" return false;
            exponent = exponent * 10 + cast(int) (c - #char "0");
            i += 1;
        }
    }

    if negative_exponent exponent = -exponent;

    exponent -= fraction;

    while count > 1 && coefficient[count - 1] == #char "0" {
        count -= 1;
        exponent += 1;
    }

    wanted: int;
    if literal.value_flags & .REQUIRES_FLOAT64 wanted = WANTED_DIGITS_REQUIRES_FLOAT64;
    else if literal.value_flags & .DEFAULTS_TO_FLOAT64 wanted = WANTED_DIGITS_DEFAULTS_TO_FLOAT64;

    if value == 0 && wanted > 0 {
        // Underflow provides the same zero bits with the requested precision flags.
        Basic.append(builder, "0.");
        for j: 1..wanted - 1 Basic.append(builder, "0");

        Basic.append(builder, "1e-999");

        return true;
    }

    if wanted == 0 {
        for j: 0..count - 1 Basic.append(builder, coefficient[j]);
        Basic.append(builder, ".0");
    } else {
        if count <= wanted {
            Basic.append(builder, "0.");
            for j: 1..wanted - count Basic.append(builder, "0");
            for j: 0..count - 1 Basic.append(builder, coefficient[j]);
        } else {
            for j: 0..count - 1 {
                if j == count - wanted Basic.append(builder, ".");
                Basic.append(builder, coefficient[j]);
            }
        }
    }

    Basic.print_to_builder(builder, "e%", exponent + wanted);

    return true;
}

#scope_file

// Writes the finite, nonzero `value` with the fewest digits that read back as it: in full from 0.0000001 up to 1e21,
// with an exponent outside that.
shortest :: (builder: *Basic.String_Builder, value: float64) {
    spelled: string;

    for width: 0..16 {
        if spelled Basic.free(spelled);

        spelled = Basic.sprint("%", Basic.formatFloat(value, trailing_width = width, mode = .SCIENTIFIC, zero_removal = .NO));
        read, ok := Basic.string_to_float64(spelled);

        // jailint: allow(float_equality): the digits are enough exactly when they give the same value
        if ok && read == value break;
    }

    defer Basic.free(spelled);

    digits: [32] u8;
    count, exponent: int;
    i := 0;

    if spelled[i] == #char "-" {
        Basic.append(builder, "-");
        i += 1;
    }

    while i < spelled.count && spelled[i] != #char "e" {
        if spelled[i] != #char "." {
            digits[count] = spelled[i];
            count += 1;
        }

        i += 1;
    }

    negative := false;

    for i + 1..spelled.count - 1 {
        if spelled[it] == #char "-" negative = true;
        else if spelled[it] != #char "+" exponent = exponent * 10 + cast(int) (spelled[it] - #char "0");
    }

    if negative exponent = -exponent;

    while count > 1 && digits[count - 1] == #char "0" count -= 1;

    if exponent < -7 || exponent >= 21 {
        Basic.append(builder, digits[0]);
        Basic.append(builder, ".");

        if count == 1 Basic.append(builder, "0");

        for 1..count - 1 Basic.append(builder, digits[it]);

        Basic.print_to_builder(builder, "e%", exponent);
    } else if exponent < 0 {
        Basic.append(builder, "0.");

        for 1..-exponent - 1 Basic.append(builder, "0");
        for 0..count - 1 Basic.append(builder, digits[it]);
    } else {
        for 0..exponent Basic.append(builder, ifx it < count then digits[it] else cast(u8) #char "0");

        Basic.append(builder, ".");

        if count <= exponent + 1 Basic.append(builder, "0");

        for exponent + 1..count - 1 Basic.append(builder, digits[it]);
    }
}

WANTED_DIGITS_REQUIRES_FLOAT64 :: 9;
WANTED_DIGITS_DEFAULTS_TO_FLOAT64 :: 8;

C :: #import "Compiler";
Basic :: #import "Basic";
