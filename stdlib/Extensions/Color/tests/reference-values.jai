// Ours: reference values from independent implementations of the published definitions, written by the generator at test time.
// Seeded sRGB colors with linear, Oklab, Oklch, HSL, HSV, WCAG luminance and contrast against white,
// from an independent implementation (exact fractions and 64-bit floats, CSS Color Level 4 matrices).
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Color";

Generated_Case :: struct {
    r: u8;
    g: u8;
    b: u8;
    linear_r: float64;
    linear_g: float64;
    linear_b: float64;
    lab_l: float64;
    lab_a: float64;
    lab_b: float64;
    lch_c: float64;
    lch_h: float64;
    hsl_h: float64;
    hsl_s: float64;
    hsl_l: float64;
    hsv_h: float64;
    hsv_s: float64;
    hsv_v: float64;
    luminance: float64;
    contrast_with_white: float64;
}

within :: (got: float64, want: float64, tolerance: float64, label: string, loc := #caller_location) {
    if abs(got - want) <= tolerance return;
    expect(false, tprint("%: got %, want % (tolerance %)", label, got, want, tolerance), loc);
}

// Hue is an angle: 359.99 and 0.01 are close.
within_hue :: (got: float64, want: float64, tolerance: float64, label: string, loc := #caller_location) {
    difference := abs(got - want);
    if difference > 180 difference = 360 - difference;
    if difference <= tolerance return;
    expect(false, tprint("%: got %, want % (tolerance %)", label, got, want, tolerance), loc);
}

Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

// The tables, written by tools/conformance/color/generate.py into the output directory when the tests run.
#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("color-conformance/cases.jai"));

decodes_to_linear_light :: () {
    for GENERATED_CASES {
        label := tprint("srgb % % %", it.r, it.g, it.b);
        linear := to_linear(Srgb8.{ it.r, it.g, it.b });

        within(linear.r, it.linear_r, 0.0000002, label);
        within(linear.g, it.linear_g, 0.0000002, label);
        within(linear.b, it.linear_b, 0.0000002, label);
    }
} @test

converts_to_oklab_and_oklch :: () {
    for GENERATED_CASES {
        label := tprint("srgb % % %", it.r, it.g, it.b);
        lab := to_oklab(Srgb8.{ it.r, it.g, it.b });

        within(lab.l, it.lab_l, 0.00002, label);
        within(lab.a, it.lab_a, 0.00002, label);
        within(lab.b, it.lab_b, 0.00002, label);

        lch := to_oklch(Srgb8.{ it.r, it.g, it.b });

        within(lch.c, it.lch_c, 0.00002, label);
        // Below this chroma the hue is dominated by rounding noise, and the module reports 0 for it.
        if it.lch_c > 0.002 within_hue(lch.h, it.lch_h, 0.01, label);
    }
} @test

oklab_round_trips_to_the_same_byte :: () {
    for GENERATED_CASES {
        label := tprint("srgb % % %", it.r, it.g, it.b);
        want := Srgb8.{ it.r, it.g, it.b };

        expect(to_srgb8(to_oklab(want)) == want, label);
        expect(to_srgb8(to_oklch(want)) == want, label);
        expect(to_srgb8(to_hsl(want)) == want, label);
        expect(to_srgb8(to_hsv(want)) == want, label);
    }
} @test

converts_to_hsl_and_hsv :: () {
    for GENERATED_CASES {
        label := tprint("srgb % % %", it.r, it.g, it.b);
        hsl := to_hsl(Srgb8.{ it.r, it.g, it.b });

        within_hue(hsl.h, it.hsl_h, 0.001, label);
        within(hsl.s, it.hsl_s, 0.000002, label);
        within(hsl.l, it.hsl_l, 0.000002, label);

        hsv := to_hsv(Srgb8.{ it.r, it.g, it.b });

        within_hue(hsv.h, it.hsv_h, 0.001, label);
        within(hsv.s, it.hsv_s, 0.000002, label);
        within(hsv.v, it.hsv_v, 0.000002, label);
    }
} @test

computes_wcag_luminance_and_contrast :: () {
    for GENERATED_CASES {
        label := tprint("srgb % % %", it.r, it.g, it.b);
        color := Srgba8.{ it.r, it.g, it.b, 255 };
        within(luminance(color), it.luminance, 0.0000005, label);
        within(contrast_ratio(color, WHITE), it.contrast_with_white, it.contrast_with_white * 0.000001, label);
    }
} @test
