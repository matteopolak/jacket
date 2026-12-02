// Conformance tests for Extensions/Pack against values computed in Python by
// tools/generators/generate_pack_expected.py:
//
// - all 65,536 half bit patterns decoded, and float32 values encoded to half (including every kind
//   of tie), checked against the IEEE binary16 codec of Python's `struct`;
// - R11G11B10F decoding of every code and encoding of random values and ties;
// - RGB9E5 encoding and decoding by the shared-exponent algorithm in exact rational arithmetic.
//
// Regenerate tests/data/expected.jai with
// `PYTHONPATH=tools python3 tools/generators/generate_pack_expected.py`.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Pack";
#load "data/expected.jai";

// The numbers in a table of hexadecimal words separated by white space.
hex_words :: (text: string) -> [..] u64 {
    words: [..] u64;
    value: u64 = 0;
    in_word := false;

    for text {
        c := it;
        digit: s64 = -1;

        if c >= #char "0" && c <= #char "9" digit = c - #char "0";
        else if c >= #char "a" && c <= #char "f" digit = c - #char "a" + 10;

        if digit >= 0 {
            value = value * 16 + cast(u64) digit;
            in_word = true;
        } else if in_word {
            array_add(*words, value);
            value = 0;
            in_word = false;
        }
    }

    if in_word array_add(*words, value);

    return words;
}

is_nan_bits :: (bits: u32) -> bool {
    return (bits & 0x7fffffff) > 0x7f800000;
}

every_half_decodes_to_its_float :: () {
    words := hex_words(HALF_DECODED);

    defer array_free(words);
    expect(words.count == 65536, tprint("% words", words.count));

    wrong := 0;

    for h: 0..65535 {
        got := cast,force(u32) to_float(Half.{ cast(u16) h });
        if got != cast(u32) words[h] {
            wrong += 1;
            if wrong <= 5 print("half 0x% decoded to 0x% instead of 0x%\n", FormatInt.{ value = h, base = 16 }, FormatInt.{ value = got, base = 16 }, FormatInt.{ value = words[h], base = 16 });
        }
    }

    expect(wrong == 0, tprint("% half patterns decode wrongly", wrong));
} @test

floats_round_to_the_nearest_half_ties_to_even :: () {
    words := hex_words(HALF_ENCODED);

    defer array_free(words);
    expect(words.count % 2 == 0 && words.count > 10000, tprint("% words", words.count));

    wrong := 0;

    for i: 0..words.count / 2 - 1 {
        input := cast(u32) words[2 * i];
        expected := cast(u16) words[2 * i + 1];
        got := to_half(cast,force(float32) input).bits;

        if got != expected {
            wrong += 1;
            if wrong <= 5 print("float 0x% became half 0x% instead of 0x%\n", FormatInt.{ value = input, base = 16 }, FormatInt.{ value = got, base = 16 }, FormatInt.{ value = expected, base = 16 });
        }
    }

    expect(wrong == 0, tprint("% of % float32 values convert wrongly", wrong, words.count / 2));
} @test

nan_converts_to_nan_and_keeps_its_sign :: () {
    for pattern: u32.[0x7fc00000, 0xffc00000, 0x7f800001, 0xff800001, 0x7fffffff, 0xffffffff, 0x7fa5a5a5] {
        h := to_half(cast,force(float32) pattern);
        back := cast,force(u32) to_float(h);

        expect((h.bits & 0x7c00) == 0x7c00 && (h.bits & 0x3ff) != 0, tprint("0x% is not a NaN half: 0x%", FormatInt.{ value = pattern, base = 16 }, FormatInt.{ value = h.bits, base = 16 }));
        expect(is_nan_bits(back), "a NaN half decodes to a NaN");
        expect((h.bits >> 15) == cast(u16) (pattern >> 31), "NaN keeps its sign");
    }
} @test

every_half_survives_a_round_trip :: () {
    // Converting a half to float32 and back gives the same bits, except that NaN comes back quiet.
    for h: 0..65535 {
        bits := cast(u16) h;
        back := to_half(to_float(Half.{ bits }));
        nan := (bits & 0x7c00) == 0x7c00 && (bits & 0x3ff) != 0;

        if nan {
            expect((back.bits & 0x7e00) == 0x7e00 && (back.bits & 0x8000) == (bits & 0x8000), "NaN stays a quiet NaN with its sign");
        } else {
            expect(back.bits == bits, tprint("0x% came back as 0x%", FormatInt.{ value = h, base = 16 }, FormatInt.{ value = back.bits, base = 16 }));
        }
    }
} @test

r11g11b10_codes_decode_to_their_values :: () {
    for R11_VALUES {
        got := unpack_r11g11b10f(cast(u32) it_index);

        expect(got.x == cast(float32) it, tprint("red code % gave %, expected %", it_index, got.x, it));

        // The same code in the green position.
        green := unpack_r11g11b10f(cast(u32) it_index << 11);

        expect(green.y == cast(float32) it, tprint("green code % gave %", it_index, green.y));
    }

    for B10_VALUES {
        got := unpack_r11g11b10f(cast(u32) it_index << 22);
        expect(got.z == cast(float32) it, tprint("blue code % gave %, expected %", it_index, got.z, it));
    }
} @test

r11g11b10_encodes_to_the_nearest_code :: () {
    for c: SMALL_FLOAT_CASES {
        x := cast,force(float32) c.bits;
        word := pack_r11g11b10f(.{ x, x, x });
        r := word & 0x7ff;
        g := (word >> 11) & 0x7ff;
        b := word >> 22;

        expect(r == c.r11 && g == c.r11, tprint("0x% (%): red/green code % and %, expected %", FormatInt.{ value = c.bits, base = 16 }, x, r, g, c.r11));
        expect(b == c.b10, tprint("0x% (%): blue code %, expected %", FormatInt.{ value = c.bits, base = 16 }, x, b, c.b10));
    }
} @test

r11g11b10_nan_stays_nan_and_the_codes_are_the_defined_ones :: () {
    nan := cast,force(float32) 0x7fc00000;
    v := unpack_r11g11b10f(pack_r11g11b10f(.{ nan, nan, nan }));

    expect(v.x != v.x && v.y != v.y && v.z != v.z, "NaN stays NaN");

    inf := cast,force(float32) 0x7f800000;
    word := pack_r11g11b10f(.{ inf, -inf, 1.0e20 });

    expect((word & 0x7ff) == 0x7c0 && ((word >> 11) & 0x7ff) == 0 && (word >> 22) == 0x3e0, tprint("infinities: 0x%", FormatInt.{ value = word, base = 16 }));
} @test

shared_exponent_packs_like_the_algorithm :: () {
    wrong := 0;

    for c: SHARED_EXPONENT_CASES {
        r := cast,force(float32) c.r;
        g := cast,force(float32) c.g;
        b := cast,force(float32) c.b;
        got := pack_rgb9e5(.{ r, g, b });

        if got != c.word {
            wrong += 1;
            if wrong <= 5 print("(%, %, %) packed to 0x% instead of 0x%\n", r, g, b, FormatInt.{ value = got, base = 16 }, FormatInt.{ value = c.word, base = 16 });
        }
    }

    expect(wrong == 0, tprint("% of % triples pack wrongly", wrong, SHARED_EXPONENT_CASES.count));
} @test

shared_exponent_unpacks_to_the_exact_values :: () {
    for c: SHARED_EXPONENT_VALUES {
        got := unpack_rgb9e5(c.word);
        expect(cast(float64) got.x == c.r && cast(float64) got.y == c.g && cast(float64) got.z == c.b, tprint("0x% unpacked to %, expected (%, %, %)", FormatInt.{ value = c.word, base = 16 }, got, c.r, c.g, c.b));
    }
} @test
