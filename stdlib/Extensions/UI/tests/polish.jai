// Label elision and the vertical separator.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    long_labels_end_in_an_ellipsis_in_a_narrow_cell :: () {
        ui := headless();

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for row(.{ align = .START }) {
                for column(.{ width = 60 }) {
                    label("A very long caption indeed");
                    label("Hi");
                    label("A very long caption indeed", .{ no_elide = true });
                }
            }
        });
        frame(*ui);

        long := find_label(*ui, "A very long caption indeed");
        shown := fit_text(*ui, long, long.text);

        expect(shown.count < long.text.count);
        expect_equal(string.{ 3, shown.data + shown.count - 3 }, "…");
        expect(shaped_width(*ui.text, shown, long.text_style) <= 60.01);

        short := find_label(*ui, "Hi");

        expect_equal(fit_text(*ui, short, short.text), "Hi");
    } @test

    vertical_separators_keep_their_height_in_a_centred_row :: () {
        ui := headless();

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for row(.{ align = .CENTER }) {
                label("a");
                vertical_separator();
                label("b");
            }
        });
        frame(*ui);

        bar := find_role(*ui, .SEPARATOR, 0);

        expect_equal(bar.rect.w, 1.0);
        expect_equal(bar.rect.h, 16.0);
    } @test
}
