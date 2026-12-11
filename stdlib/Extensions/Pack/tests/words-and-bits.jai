// Normalized values packed into one word, and the bit packer's flags, alignment and edge widths.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Pack";

unorm4x8_puts_x_in_the_lowest_byte :: () {
    expect_equal(pack_unorm4x8(Vec4.{ 1, 0, 0, 1 }), 0xff0000ff);
    expect_equal(pack_unorm4x8(Vec4.{ 0, 0, 0, 0 }), 0);
    expect_equal(pack_unorm4x8(Vec4.{ 1, 1, 1, 1 }), 0xffffffff);
    expect_equal(pack_unorm4x8(Vec4.{ 0.5, 0.25, 0.75, 0 }), 0x00bf4080);
    expect_equal(pack_unorm4x8(Vec4.{ 4, -4, 1.5, -0.1 }), 0x00ff00ff);

    zero: float32;
    nan := zero / zero;

    expect_equal(pack_unorm4x8(Vec4.{ nan, 1, nan, 1 }), 0xff00ff00);
} @test

unorm4x8_round_trips_every_byte :: () {
    for 0..255 {
        b := cast(u32) it;
        word := b | ((255 - b) << 8) | (((b * 7) % 256) << 16) | (((b * 13) % 256) << 24);
        expect_equal(pack_unorm4x8(unpack_unorm4x8(word)), word, tprint("byte %", it));
    }

    v := unpack_unorm4x8(0x80402010);

    expect_near(v.x, 16.0 / 255, 1.0e-7);
    expect_near(v.y, 32.0 / 255, 1.0e-7);
    expect_near(v.z, 64.0 / 255, 1.0e-7);
    expect_near(v.w, 128.0 / 255, 1.0e-7);
} @test

snorm4x8_uses_twos_complement_bytes :: () {
    expect_equal(pack_snorm4x8(Vec4.{ 1, -1, 0, 0 }), 0x0000817f);
    expect_equal(pack_snorm4x8(Vec4.{ 0, 0, -1, 1 }), 0x7f810000);
    expect_equal(pack_snorm4x8(Vec4.{ 9, -9, 0, 0 }), 0x0000817f);
    expect_equal(pack_snorm4x8(Vec4.{ 0.5, -0.5, 0, 0 }), 0x0000c040);

    zero: float32;
    nan := zero / zero;

    expect_equal(pack_snorm4x8(Vec4.{ nan, nan, nan, nan }), 0);

    // -128 is not produced, and reads as -1.
    v := unpack_snorm4x8(0x00008000);

    expect(v.x == 0 && v.y == -1, "-128 reads as -1");
} @test

snorm4x8_round_trips_every_code_but_minus_128 :: () {
    for -127..127 {
        b := cast(u32) (it & 255);
        word := b | (b << 8) | (b << 16) | (b << 24);
        expect_equal(pack_snorm4x8(unpack_snorm4x8(word)), word, tprint("code %", it));
    }
} @test

unorm2x16_puts_x_in_the_low_half :: () {
    expect_equal(pack_unorm2x16(Vec2.{ 1, 0 }), 0x0000ffff);
    expect_equal(pack_unorm2x16(Vec2.{ 0, 1 }), 0xffff0000);
    expect_equal(pack_unorm2x16(Vec2.{ 0.5, 2 }), 0xffff8000);
    expect_equal(pack_unorm2x16(Vec2.{ -1, -1 }), 0);
    expect(unpack_unorm2x16(0xffff0000) == Vec2.{ 0, 1 }, "unpack");

    for 0..255 {
        low: u32 = cast(u32) it * 257;
        high: u32 = cast(u32) (255 - it) * 255;
        word := low | (high << 16);
        expect_equal(pack_unorm2x16(unpack_unorm2x16(word)), word, tprint("word %", word));
    }
} @test

snorm2x16_uses_signed_halves :: () {
    expect_equal(pack_snorm2x16(Vec2.{ 1, -1 }), 0x80017fff);
    expect_equal(pack_snorm2x16(Vec2.{ -1, 1 }), 0x7fff8001);
    expect_equal(pack_snorm2x16(Vec2.{ 0, 0 }), 0);
    expect_equal(pack_snorm2x16(Vec2.{ -7, 7 }), 0x7fff8001);
    expect(unpack_snorm2x16(0x80017fff) == Vec2.{ 1, -1 }, "unpack");
    v := unpack_snorm2x16(0x80000000);

    expect(v.x == 0 && v.y == -1, "-32768 reads as -1");

    for -32767..32767 {
        if it % 251 != 0 continue;
        h := cast(u32) (it & 0xffff);
        word := h | (h << 16);
        expect_equal(pack_snorm2x16(unpack_snorm2x16(word)), word, tprint("code %", it));
    }
} @test

bools_are_single_bits_in_order :: () {
    w: Bit_Writer;
    pattern := bool.[true, false, false, true, true, false, true, false, true, true];

    for pattern write_bool(*w, it);

    expect_equal(w.bit_count, 10);
    bytes := bit_writer_bytes(*w);

    expect(bytes.count == 2 && bytes[0] == 0x59 && bytes[1] == 0x03, "first bool is bit 0");

    r := Bit_Reader.{ bytes = bytes };
    for pattern expect(read_bool(*r) == it, tprint("bool %", it_index));

    expect(!r.overrun, "no overrun yet");
    expect_equal(r.position, 10);
    free_bit_writer(*w);
} @test

reader_overrun_after_an_exact_end :: () {
    data := u8.[0xff];
    r := Bit_Reader.{ bytes = data };

    expect_equal(read_bits(*r, 8), 255);
    expect(!r.overrun, "exact end is fine");
    expect(!read_bool(*r), "past the end reads false");
    expect(r.overrun, "overrun is set");

    empty: Bit_Reader;

    expect_equal(read_bits(*empty, 64), 0);
    expect(empty.overrun, "empty reader overruns");
} @test

zero_width_reads_and_writes_do_nothing :: () {
    w: Bit_Writer;

    write_bits(*w, 0xffff, 0);
    expect_equal(w.bit_count, 0);
    expect_equal(w.bytes.count, 0);

    data := u8.[0xff];
    r := Bit_Reader.{ bytes = data };

    expect_equal(read_bits(*r, 0), 0);
    expect(r.position == 0 && !r.overrun, "nothing consumed");
} @test

full_width_values_round_trip :: () {
    values := u64.[0, 1, 0x8000000000000000, 0xffffffffffffffff, 0x0123456789abcdef, 0xfedcba9876543210];

    for width: 1..64 {
        w: Bit_Writer;
        for values write_bits(*w, it, width);

        expect_equal(w.bit_count, width * values.count);

        r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };
        one: u64 = 1;
        mask: u64 = 0xffffffffffffffff;

        if width < 64 mask = (one << cast(u64) width) - 1;

        for values expect(read_bits(*r, width) == (it & mask), tprint("value % at width %", it_index, width));

        expect(!r.overrun, "no overrun");
        free_bit_writer(*w);
    }
} @test

unaligned_writes_land_in_the_right_bytes :: () {
    w: Bit_Writer;

    write_bits(*w, 1, 1);
    write_bits(*w, 0xffffffff, 32);
    write_bits(*w, 0, 7);
    expect_equal(w.bit_count, 40);
    bytes := bit_writer_bytes(*w);

    expect(bytes.count == 5 && bytes[0] == 0xff && bytes[1] == 0xff && bytes[2] == 0xff && bytes[3] == 0xff && bytes[4] == 0x01, "all ones shifted by one");
    free_bit_writer(*w);
} @test

align_and_skip_agree :: () {
    w: Bit_Writer;

    write_bits(*w, 0b101, 3);
    align_to_byte(*w);
    expect_equal(w.bit_count, 8);
    align_to_byte(*w);
    expect_equal(w.bit_count, 8);
    write_bits(*w, 0xaa, 8);
    write_bool(*w, true);
    align_to_byte(*w);
    write_bits(*w, 0x7, 3);
    expect_equal(w.bit_count, 27);
    bytes := bit_writer_bytes(*w);

    expect(bytes.count == 4 && bytes[0] == 5 && bytes[1] == 0xaa && bytes[2] == 1 && bytes[3] == 7, "padding is zero");

    r := Bit_Reader.{ bytes = bytes };

    expect_equal(read_bits(*r, 3), 5);
    skip_to_byte(*r);
    expect_equal(r.position, 8);
    skip_to_byte(*r);
    expect_equal(r.position, 8);
    expect_equal(read_bits(*r, 8), 0xaa);
    expect(read_bool(*r), "flag");
    skip_to_byte(*r);
    expect_equal(read_bits(*r, 3), 7);
    expect(!r.overrun, "no overrun");
    free_bit_writer(*w);
} @test

quantize_covers_the_range_exactly :: () {
    for bits: 1..16 {
        top := (cast(u64) 1 << cast(u64) bits) - 1;

        expect_equal(quantize(-5, -2, 3, bits), 0);
        expect_equal(quantize(-2, -2, 3, bits), 0);
        expect_equal(quantize(3, -2, 3, bits), top);
        expect_equal(quantize(10, -2, 3, bits), top);
        expect_equal(dequantize(0, -2, 3, bits), -2.0);
        expect_equal(dequantize(top, -2, 3, bits), 3.0);

        step := 5.0 / cast(float32) top;

        for level: 0..min(top, 40) {
            x := dequantize(level, -2, 3, bits);
            expect_equal(quantize(x, -2, 3, bits), level, tprint("level % of % bits", level, bits));
            expect_near(x, -2 + step * cast(float32) level, 1.0e-5);
        }
    }

    zero: float32;
    nan := zero / zero;

    expect_equal(quantize(nan, 0, 1, 8), 0);
} @test

quantize_takes_every_width :: () {
    all: u64 = 0xffff_ffff_ffff_ffff;

    // 64 bits: the top level is every bit set, and the middle is the top bit.
    expect_equal(quantize(3, -2, 3, 64), all);
    expect_equal(quantize(0.5, 0, 1, 64), cast(u64) 1 << 63);
    expect_equal(dequantize(all, -2, 3, 64), 3.0);
    expect_equal(quantize(3, -2, 3, 65), all);
    expect_equal(dequantize(all, -2, 3, 1000), 3.0);

    // No bits: the one level is `low`, as a 0-bit write and read give.
    for bits: s64.[0, -1, -64, -1000] {
        expect_equal(quantize(3, -2, 3, bits), 0);
        expect_equal(quantize(0.5, -2, 3, bits), 0);
        expect_equal(dequantize(0, -2, 3, bits), -2.0);
    }

    w: Bit_Writer;

    write_quantized(*w, 0.75, 0, 1, 0);
    write_quantized(*w, 0.75, 0, 1, 64);
    r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };

    expect_equal(read_quantized(*r, 0, 1, 0), 0.0);
    expect_equal(read_quantized(*r, 0, 1, 64), 0.75);
    free_bit_writer(*w);

    // Bounds that are not numbers leave nothing to measure against.
    zero: float32;
    nan := zero / zero;
    inf := 1 / zero;

    expect_equal(quantize(0.5, nan, 1, 8), 0);
    expect_equal(quantize(0.5, 0, nan, 8), 0);
    expect_equal(quantize(0.5, -inf, 1, 8), 0);
} @test

quantized_values_stay_within_half_a_level :: () {
    for bits: 2..20 {
        half_step := 20.0 / cast(float32) ((cast(u64) 1 << cast(u64) bits) - 1) / 2;

        for i: 0..200 {
            x := -10.0 + 20.0 * cast(float32) i / 200;
            w: Bit_Writer;

            write_quantized(*w, x, -10, 10, bits);
            r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };
            got := read_quantized(*r, -10, 10, bits);

            expect(abs(got - x) <= half_step * 1.001 + 1.0e-5, tprint("% at % bits came back as %", x, bits, got));
            free_bit_writer(*w);
        }
    }
} @test
