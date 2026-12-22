// `ellipsize` keeps the longest start of the text that leaves room for the "…", wherever the text would be cut.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    // The answer worked out one character at a time.
    longest_start :: (ui: *UI_State, text: string, style: Text_Style, room: float) -> string {
        if shaped_width(*ui.text, text, style) <= room return text;

        fits := 0;

        for 1..text.count - 1 {
            if (text[it] & 0xC0) == 0x80 continue;
            if shaped_width(*ui.text, string.{ it, text.data }, style) + shaped_width(*ui.text, "…", style) <= room fits = it;
        }

        return tprint("%…", string.{ fits, text.data });
    }

    text_is_cut_as_late_as_it_can_be :: () {
        ui := headless();

        defer free(*ui);
        style := Text_Style.{ size = 10 };

        // A tab is wider than the "…": there is room for all but the last character, and not for that.
        for text: string.["hello world", "abc\t", "\t", "漢b", "a漢字é", "éé\té", "x"] {
            for 0..70 {
                room := cast(float) it;

                expect_equal(ellipsize(*ui, text, style, room), longest_start(*ui, text, style, room));
            }
        }
    } @test
}
