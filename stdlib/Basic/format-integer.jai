// Print settings for one integer: base, minimum digits, padding and digit separators. Build one
// with `formatInt`.
// Sources: [@jblow-stream-2026-03-21-compiler-bit-then-game-debugging, 1:15:09], [@gufnz/jai, inlineBug.jai:1], [@gabrielmfern/count-lines, count-lines.jai:140]
FormatInt :: Shared_Print.FormatInt;

// Wraps an integer for `print` so it comes out in another base, padded, or grouped.
//
// ```jai
// assert(tprint("%", formatInt(255, base = 16)) == "ff");
// assert(tprint("%", formatInt(7, minimum_digits = 3)) == "007");
// assert(tprint("%", formatInt(1234567, digits_per_comma = 3, comma_string = ",")) == "1,234,567");
// ```
//
// - base: from 2 to 64. Digits past 9 are `a` to `z`, then `A` to `Z`.
// - minimum_digits: pads the digits with `padding` up to this many. A minus sign is not counted.
// - padding: the byte used to pad, `0` by default.
// - digits_per_comma: puts `comma_string` between groups of this many digits, counted from the right.
//   0 for no groups.
// - comma_string: what goes between the groups, for example `","`.
// Sources: [@jblow-stream-2025-03-17-documentholio, 0:55:19], [@jblow-stream-2021-07-21-discussion-about-notes, 2:22:18], [@mimhufford/adventofcode, 2015/2015.jai:7]
formatInt :: (value: Any, base := 10, minimum_digits := 1, padding: u8 = #char "0", digits_per_comma: u16 = 0, comma_string := "") -> FormatInt {
    result: FormatInt;
    result.value = value;
    result.base = base;
    result.minimum_digits = minimum_digits;
    result.padding = padding;
    result.digits_per_comma = digits_per_comma;
    result.comma_string = comma_string;

    return result;
}

// Appends the integer in `format` to `builder`, as `print` does with a [FormatInt]. A null `Any`
// prints `(null Any)`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// print_integer(*builder, formatInt(255, base = 16));
// assert(builder_to_string(*builder,, temp) == "ff");
// ```
// Sources: [@dbechrd/jai-trivial, module.jai:171], [@sjorsdonkers/toml-jai, src/datetime.jai:133], [@dlandahl/theos-2, kernel/modules/Bitfield.jai:205]
print_integer :: (builder: *String_Builder, format: FormatInt) #no_aoc {
    info := format.value.type;
    if !info || !format.value.value_pointer {
        append(builder, "(null Any)");
        return;
    }

    if info.type != .INTEGER info = formatter_base_type(info);

    assert(info != null && info.type == .INTEGER, "FormatInt requires an integer value");
    integer := cast(*Type_Info_Integer) info;
    pointer := format.value.value_pointer;

    if info.runtime_size == 16 {
        // Two words, so printing needs no 128-bit arithmetic of its own.
        words := cast(*u64) pointer;
        low, high := words[LOW_WORD_OF_16], words[1 - LOW_WORD_OF_16];

        if integer.signed && format.base == 10 && (high >> 63) != 0 {
            append(builder, cast(u8) 45);
            // The magnitude: the two's complement of both words.
            low = ~low + 1;
            high = ~high;
            if low == 0 high += 1;
        }

        print_u128_base_n(builder, high, low, format);

        return;
    }

    value: u64 = ---;

    // One read of the value; signed base-10 values are sign-extended so the minus sign can be split off.
    if integer.signed && format.base == 10 {
        signed: s64 = ---;
        if info.runtime_size == 1 signed = (cast(*s8) pointer).*;
        else if info.runtime_size == 2 signed = (cast(*s16) pointer).*;
        else if info.runtime_size == 4 signed = (cast(*s32) pointer).*;
        else signed = get_s64_from_void_pointer(pointer, info.runtime_size);

        value = cast,no_check(u64) signed;

        if signed < 0 {
            append(builder, cast(u8) 45);
            value = 0 - value;
        }
    } else {
        value = get_u64_from_void_pointer(pointer, info.runtime_size);
    }

    print_u64_base_n(builder, value, format);
}

// Appends `v` in `format.base` (2 to 64), padded to `format.minimum_digits` (at most 64) and with
// the format's digit separators; `format.value` is not read. A base outside 2 to 64 fails an assert.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// print_u64_base_n(*builder, 5, formatInt(0, base = 2, minimum_digits = 4));
// assert(builder_to_string(*builder,, temp) == "0101");
// ```
// Sources: [@stuart-mouse/jai-gon, serialize.jai:146]
print_u64_base_n :: (builder: *String_Builder, v: u64, format: FormatInt) #no_abc {
    assert(format.base >= 2 && format.base <= 64);
    assert(format.minimum_digits >= 0);

    // Digits are written from the end of the buffer towards the front, so they come out in order.
    text: [64] u8 = ---;
    start := write_digits(*text, v, cast(u64) format.base);

    append_digits(builder, text, start, format);
}

#scope_file
// The `u128` `high:low`, too big for [print_u64_base_n] when `high` is not 0: its digits, then
// the same padding and separators. The value is divided as four 32-bit limbs, so each step's
// remainder and next limb fit a `u64`.
print_u128_base_n :: (builder: *String_Builder, high: u64, low: u64, format: FormatInt) #no_abc {
    if high == 0 {
        print_u64_base_n(builder, low, format);
        return;
    }

    assert(format.base >= 2 && format.base <= 64);
    assert(format.minimum_digits >= 0);
    text: [128] u8 = ---;
    start := text.count;
    base := cast(u64) format.base;
    limbs: [4] u64 = .[high >> 32, high & 0xffff_ffff, low >> 32, low & 0xffff_ffff];

    while limbs[0] | limbs[1] | limbs[2] | limbs[3] {
        remainder: u64;

        for *limbs {
            current := (remainder << 32) | it.*;
            it.* = current / base;
            remainder = current % base;
        }

        start -= 1;
        text[start] = DIGITS[cast(s64) remainder];
    }

    append_digits(builder, text, start, format);
}

// Appends the digits at `text[start..]`, padded to `format.minimum_digits` (at most the size of
// `text`) and with the format's digit separators.
append_digits :: (builder: *String_Builder, text: [] u8, start: s64, format: FormatInt) #no_abc {
    count := text.count - start;
    remaining := max(count, min(format.minimum_digits, text.count));

    if format.digits_per_comma == 0 {
        // No separators: the padding goes in front of the digits and everything is appended at once.
        while text.count - start < remaining {
            start -= 1;
            text[start] = format.padding;
        }

        append(builder, text.data + start, remaining);

        return;
    }

    // Position `remaining - 1` is the most significant one; digit k from the right is text[63 - k].
    while remaining > 0 {
        remaining -= 1;
        if remaining >= count append(builder, format.padding);
        else append(builder, text[text.count - 1 - remaining]);
        if remaining > 0 && remaining % cast(s64) format.digits_per_comma == 0 append(builder, format.comma_string);
    }
}

DIGITS :: "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_.";

// Writes the digits of `value` at the end of `text` and returns the index of the first one.
write_digits :: (text: *[64] u8, value: u64, base: u64) -> s64 #no_abc {
    position := text.count;
    rest := value;

    if base == 10 {
        // Constant divisors become multiplications, and each one yields two digits.
        while rest >= 100 {
            pair := cast(s64) (rest % 100) * 2;

            rest /= 100;
            position -= 2;
            text.*[position] = DECIMAL_PAIRS[pair];
            text.*[position + 1] = DECIMAL_PAIRS[pair + 1];
        }

        if rest >= 10 {
            pair := cast(s64) rest * 2;
            position -= 2;
            text.*[position] = DECIMAL_PAIRS[pair];
            text.*[position + 1] = DECIMAL_PAIRS[pair + 1];
        } else {
            position -= 1;
            text.*[position] = cast(u8) (#char "0" + rest);
        }

        return position;
    }

    if (base & (base - 1)) == 0 {
        // Powers of two: each digit is a group of bits.
        shift: u64;
        while ((cast(u64) 1) << shift) < base shift += 1;

        mask := base - 1;

        while true {
            position -= 1;
            text.*[position] = DIGITS[cast(s64) (rest & mask)];
            rest >>= shift;
            if rest == 0 break;
        }

        return position;
    }

    while true {
        position -= 1;
        text.*[position] = DIGITS[cast(s64) (rest % base)];
        rest /= base;
        if rest == 0 break;
    }

    return position;
}
