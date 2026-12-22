#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Font";
    #import "Extensions/Testing";

    // What the module reads the environment with is its own: a program may have an `Env` too.
    #assert !#exists(Env);

    // A UI made with synthetic fonts that later loads the platform's measures with the real ones.
    system_fonts_replace_the_synthetic_ones :: () {
        text: Text_System;

        defer free(*text);

        expect_equal(load_system_fonts(*text), "");

        style := Text_Style.{ size = 20 };

        expect(glyph_advance(*text, #char "i", style) < glyph_advance(*text, #char "m", style));
        expect_equal(text_width(*text, "im", style), glyph_advance(*text, #char "i", style) + glyph_advance(*text, #char "m", style));

        style.font = .MONO;
        expect_equal(glyph_advance(*text, #char "i", style), glyph_advance(*text, #char "m", style));
    } @test
}
