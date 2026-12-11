// Hex text and packed forms, alpha compositing, and the hue-preserving lightness helpers.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Color";

rejects_malformed_hex_text :: () {
    bad := string.["", "#", "#f", "#ff", "#fffff", "#fffffff", "#fffffffff", "##fff", "#ggg", "#12345g", " #fff", "#fff ", "#ff 000", "fffffffff", "#é12", "0x123456"];
    for bad {
        c, ok := from_hex(it);
        expect(!ok, tprint("`%` is not a color", it));
        expect(c == Srgba8.{}, tprint("`%` gives the zero color", it));
    }
} @test

reads_every_length_and_case :: () {
    c, ok := from_hex("#ABCDEF");

    expect(ok && c == Srgba8.{ 0xab, 0xcd, 0xef, 255 }, "upper case");
    c, ok = from_hex("AbCdEf12");
    expect(ok && c == Srgba8.{ 0xab, 0xcd, 0xef, 0x12 }, "mixed case with alpha, no #");
    c, ok = from_hex("#09af");
    expect(ok && c == Srgba8.{ 0x00, 0x99, 0xaa, 0xff }, "short with alpha doubles each digit");
    c, ok = from_hex("fff");
    expect(ok && c == WHITE, "no # needed");
    c, ok = from_hex("#00000000");
    expect(ok && c == TRANSPARENT, "all zero");
} @test

hex_text_round_trips :: () {
    for 0..255 {
        c := Srgba8.{ cast(u8) it, cast(u8) (255 - it), cast(u8) ((it * 7) % 256), cast(u8) ((it * 13) % 256) };
        text := to_hex(c);

        defer free(text);
        expect(text.count == 9 && text[0] == #char "#", tprint("shape of %", text));
        back, ok := from_hex(text);

        expect(ok && back == c, tprint("round trip of %", text));

        opaque := without_alpha(c);
        text_rgb := to_hex(opaque);

        defer free(text_rgb);
        expect(text_rgb.count == 7, tprint("shape of %", text_rgb));
        back_rgb, ok_rgb := from_hex(text_rgb);

        expect(ok_rgb && without_alpha(back_rgb) == opaque && back_rgb.a == 255, tprint("opaque round trip of %", text_rgb));

        expect(from_hex(to_hex_value(c)) == c, "packed round trip");
        expect(from_hex_rgb(to_hex_value(with_alpha(opaque, 0)) >> 8) == opaque, "rgb unpack");
    }
} @test

writes_lowercase_zero_padded_digits :: () {
    text := to_hex(Srgba8.{ 0, 1, 15, 16 });

    defer free(text);
    expect_equal(text, "#00010f10");
    short := to_hex(Srgb8.{ 171, 205, 239 });

    defer free(short);
    expect_equal(short, "#abcdef");
} @test

to_hex_uses_the_given_allocator :: () {
    text := to_hex(RED, temp);
    expect_equal(text, "#ff0000ff");
} @test

packed_values_use_the_top_byte_for_red :: () {
    expect_equal(to_hex_value(Srgba8.{ 1, 2, 3, 4 }), 0x01020304);
    expect_equal(to_hex_value(WHITE), 0xffffffff);
    expect(from_hex(0x01020304) == Srgba8.{ 1, 2, 3, 4 }, "unpack");
    expect(from_hex_rgb(0xff000001) == Srgb8.{ 0, 0, 1 }, "from_hex_rgb ignores the high byte");
} @test

premultiply_and_back :: () {
    c := Linear_Rgba.{ 0.8, 0.4, 0.2, 0.25 };
    p := premultiply(c);

    expect_near(p.r, 0.2, 1.0e-7);
    expect_near(p.g, 0.1, 1.0e-7);
    expect_near(p.b, 0.05, 1.0e-7);
    expect_equal(p.a, 0.25);
    u := unpremultiply(p);

    expect_near(u.r, 0.8, 1.0e-6);
    expect_near(u.g, 0.4, 1.0e-6);
    expect_near(u.b, 0.2, 1.0e-6);

    gone := unpremultiply(Premultiplied_Rgba.{ 0.5, 0.5, 0.5, 0 });

    expect(gone.r == 0 && gone.g == 0 && gone.b == 0 && gone.a == 0, "zero alpha loses the color");
    negative := unpremultiply(Premultiplied_Rgba.{ 0.5, 0.5, 0.5, -1 });

    expect(negative.a == 0, "negative alpha counts as none");
} @test

over_with_extreme_alpha :: () {
    backdrop := Linear_Rgba.{ 0.1, 0.2, 0.3, 1 };
    opaque := over(Linear_Rgba.{ 0.9, 0.8, 0.7, 1 }, backdrop);

    expect(opaque.r == 0.9 && opaque.g == 0.8 && opaque.b == 0.7 && opaque.a == 1, "an opaque source hides the backdrop");
    clear := over(Linear_Rgba.{ 0.9, 0.8, 0.7, 0 }, backdrop);

    expect_near(clear.r, 0.1, 1.0e-7);
    expect_near(clear.g, 0.2, 1.0e-7);
    expect_near(clear.b, 0.3, 1.0e-7);
    expect_equal(clear.a, 1.0);

    both_clear := over(LINEAR_TRANSPARENT, LINEAR_TRANSPARENT);

    expect(both_clear.r == 0 && both_clear.a == 0, "nothing over nothing");

    dim := over(Linear_Rgba.{ 1, 0, 0, 0.5 }, Linear_Rgba.{ 0, 0, 1, 0.5 });

    expect_near(dim.a, 0.75, 1.0e-7);
    expect_near(dim.r, 0.5 / 0.75, 1.0e-6);
    expect_near(dim.b, 0.25 / 0.75, 1.0e-6);
} @test

over_is_associative :: () {
    a := premultiply(Linear_Rgba.{ 1, 0.2, 0, 0.3 });
    b := premultiply(Linear_Rgba.{ 0, 1, 0.5, 0.6 });
    c := premultiply(Linear_Rgba.{ 0.3, 0.3, 1, 0.9 });
    left := over(over(a, b), c);
    right := over(a, over(b, c));

    expect_near(left.r, right.r, 1.0e-6);
    expect_near(left.g, right.g, 1.0e-6);
    expect_near(left.b, right.b, 1.0e-6);
    expect_near(left.a, right.a, 1.0e-6);
} @test

over_agrees_across_forms :: () {
    source := Linear_Rgba.{ 0.6, 0.3, 0.9, 0.4 };
    backdrop := Linear_Rgb.{ 0.2, 0.7, 0.1 };
    direct := over(source, backdrop);
    general := over(source, with_alpha(backdrop, 1));

    expect_near(direct.r, general.r, 1.0e-6);
    expect_near(direct.g, general.g, 1.0e-6);
    expect_near(direct.b, general.b, 1.0e-6);
} @test

over_bytes_edges :: () {
    expect(over(Srgba8.{ 10, 20, 30, 255 }, WHITE) == Srgba8.{ 10, 20, 30, 255 }, "opaque source");
    expect(over(Srgba8.{ 10, 20, 30, 0 }, Srgba8.{ 40, 50, 60, 255 }) == Srgba8.{ 40, 50, 60, 255 }, "clear source");
    expect(over(TRANSPARENT, TRANSPARENT) == TRANSPARENT, "nothing over nothing");
} @test

hsl_and_hsv_known_values :: () {
    green := to_hsl(Srgb8.{ 0, 128, 0 });

    expect_near(green.h, 120, 1.0e-3);
    expect_near(green.s, 1, 1.0e-5);
    expect_near(green.l, 128.0 / 255 / 2, 1.0e-5);

    gray := to_hsl(Srgb8.{ 128, 128, 128 });

    expect(gray.h == 0 && gray.s == 0, "gray has no hue or saturation");
    black := to_hsv(Srgb8.{ 0, 0, 0 });

    expect(black.h == 0 && black.s == 0 && black.v == 0, "black");
    white := to_hsl(Srgb8.{ 255, 255, 255 });

    expect(white.s == 0 && white.l == 1, "white");

    expect(to_srgb8(Hsl.{ 0, 1, 0.5 }) == Srgb8.{ 255, 0, 0 }, "red");
    expect(to_srgb8(Hsl.{ 360, 1, 0.5 }) == Srgb8.{ 255, 0, 0 }, "360 degrees wraps to red");
    expect(to_srgb8(Hsl.{ -120, 1, 0.5 }) == Srgb8.{ 0, 0, 255 }, "negative hue wraps");
    expect(to_srgb8(Hsl.{ 840, 1, 0.5 }) == Srgb8.{ 0, 255, 0 }, "hue past a turn wraps");
    expect(to_srgb8(Hsv.{ 60, 1, 1 }) == Srgb8.{ 255, 255, 0 }, "yellow");
    expect(to_srgb8(Hsv.{ 180, 0.5, 1 }) == Srgb8.{ 128, 255, 255 }, "pale cyan");
    expect(to_srgb8(Hsv.{ 300, 1, 0 }) == Srgb8.{ 0, 0, 0 }, "zero value is black");
} @test

hsl_hsv_conversion_between_them :: () {
    hsv := to_hsv(Hsl.{ 200, 0.6, 0.0 });

    expect(hsv.s == 0 && hsv.v == 0, "black stays black");
    back := to_hsl(Hsv.{ 200, 0.6, 0.0 });

    expect(back.s == 0 && back.l == 0, "black in HSL has no saturation");
    full := to_hsl(Hsv.{ 10, 0, 1 });

    expect(full.s == 0 && full.l == 1, "white in HSL has no saturation");

    for 0..35 {
        h := cast(float32) it * 10;
        a := Hsl.{ h, 0.7, 0.3 };
        round := to_hsl(to_hsv(a));

        expect_near(round.s, a.s, 1.0e-5);
        expect_near(round.l, a.l, 1.0e-5);
    }
} @test

lighten_and_darken_extremes :: () {
    c := Srgb8.{ 200, 40, 40 };

    expect(lighten(c, 1) == Srgb8.{ 255, 255, 255 }, "all the way to white");
    expect(darken(c, 1) == Srgb8.{ 0, 0, 0 }, "all the way to black");
    expect(lighten(WHITE, 0.5) == WHITE, "white stays white");
    expect(darken(BLACK, 0.5) == BLACK, "black stays black");

    previous := to_oklab(c).l;

    for 1..10 {
        step := lighten(c, cast(float32) it / 10);
        now := to_oklab(step).l;
        expect(now >= previous - 0.01, tprint("lighten step % not monotonic", it));
        previous = now;
    }
} @test

gamut_map_keeps_lightness_and_hue :: () {
    for hue: 0..35 {
        h := cast(float32) hue * 10;
        wild := Oklch.{ 0.6, 0.5, h };
        mapped := gamut_map(wild);

        expect(in_gamut(mapped), tprint("hue % in gamut", h));
        lch := to_oklch(mapped);

        expect_near(lch.l, 0.6, 0.01);
        expect(lch.c <= wild.c, "chroma only shrinks");
        diff := lch.h - h;
        if diff > 180 diff -= 360;
        if diff < -180 diff += 360;

        expect(diff < 2 && diff > -2, tprint("hue % moved by %", h, diff));
    }

    top := gamut_map(Oklch.{ 1.5, 0.3, 10 });

    expect(top.r == 1 && top.g == 1 && top.b == 1, "above white");
    bottom := gamut_map(Oklch.{ -0.2, 0.3, 10 });

    expect(bottom.r == 0 && bottom.g == 0 && bottom.b == 0, "below black");
    gray := gamut_map(Oklch.{ 0.5, 0, 0 });

    expect_near(gray.r, gray.g, 1.0e-5);
    expect_near(gray.g, gray.b, 1.0e-5);
} @test

gamut_checks :: () {
    expect(in_gamut(Linear_Rgb.{ 0, 1, 0.5 }), "bounds are inside");
    expect(in_gamut(Linear_Rgb.{ -0.000005, 1.000005, 0 }), "within the default tolerance");
    expect(!in_gamut(Linear_Rgb.{ -0.001, 0, 0 }), "below");
    expect(!in_gamut(Linear_Rgb.{ 0, 1.001, 0 }), "above");
    expect(in_gamut(Linear_Rgb.{ 1.001, 0, 0 }, 0.01), "own tolerance");
    c := clamp_rgb(Linear_Rgb.{ 2, -1, 0.5 });

    expect(c.r == 1 && c.g == 0 && c.b == 0.5, "clamp");
    zero: float32;
    nan := zero / zero;
    n := clamp_rgb(Linear_Rgb.{ nan, 0, 0 });

    expect(n.r == 0, "NaN clamps to 0");
} @test

contrast_ratio_is_symmetric_and_bounded :: () {
    expect_equal(contrast_ratio(BLACK, WHITE), 21.0);
    expect_equal(contrast_ratio(WHITE, BLACK), 21.0);
    expect_equal(contrast_ratio(RED, RED), 1.0);
    // WCAG 2: #767676 on white is the lightest gray that reaches 4.5:1.
    expect(contrast_ratio(hex("#767676"), WHITE) >= 4.5, "767676 passes");
    expect(contrast_ratio(hex("#777777"), WHITE) < 4.5, "777777 fails");
    expect_equal(contrast_ratio(hex("#123456"), hex("#fedcba")), contrast_ratio(hex("#fedcba"), hex("#123456")));
} @test
