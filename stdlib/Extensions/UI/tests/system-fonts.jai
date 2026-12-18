#if OS != .WASM {
    #import "Basic";
    #import "Extensions/UI";
    #import "Extensions/Testing";

    // A UI made with synthetic fonts that later loads the platform's measures with the real ones.
    system_fonts_replace_the_synthetic_ones :: () {
        ui := headless();

        defer free(*ui);

        expect_equal(load_system_fonts(*ui.text), "");

        style := Text_Style.{ size = 20 };

        expect(glyph_advance(*ui.text, #char "i", style) < glyph_advance(*ui.text, #char "m", style));
        expect_equal(text_width(*ui.text, "im", style), glyph_advance(*ui.text, #char "i", style) + glyph_advance(*ui.text, #char "m", style));

        style.font = .MONO;
        expect_equal(glyph_advance(*ui.text, #char "i", style), glyph_advance(*ui.text, #char "m", style));
    } @test
}
