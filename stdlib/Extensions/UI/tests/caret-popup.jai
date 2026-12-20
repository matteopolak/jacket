// The caret's rectangle and the popup that hangs from it.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Hint :: struct {
        edit: Text_Edit;
    }

    start_hint :: (ui: *UI_State, hint: *Hint, text: string, at: int) {
        set_contents(*hint.edit, text);
        move_caret(*hint.edit, at);

        mount(ui, hint, (h: *Hint) {
            text_editor(*h.edit, .{ line_numbers = true });
        });
        frame(ui);
    }

    the_caret_rectangle_follows_the_caret :: () {
        ui := headless(.{ width = 400, height = 300, system_fonts = true });

        defer free(*ui);

        hint: Hint;

        defer free(*hint.edit);
        start_hint(*ui, *hint, "one\ntwo\nthree", 0);

        first := hint.edit.caret_rect;

        move_caret(*hint.edit, 5);
        frame(*ui);

        second := hint.edit.caret_rect;

        expect(first.h > 0);
        expect(second.y > first.y);
        expect(second.x > first.x);
        expect_equal(second.y - first.y, first.h);
    } @test

    a_popup_opens_under_the_caret_and_flips_above_near_the_bottom :: () {
        ui := headless(.{ width = 400, height = 120, system_fonts = true });

        defer free(*ui);

        hint: Hint;

        defer free(*hint.edit);

        start_hint(*ui, *hint, "short", 0);

        top := caret_popup(*ui, *hint.edit, *ui, (u: *UI_State) {
            label("hint up top");
        });

        frame(*ui);

        expect(is_open(top));

        below := find_label(*ui, "hint up top");

        expect(below.rect.y >= hint.edit.caret_rect.y + hint.edit.caret_rect.h);
        close_popup(top);
        frame(*ui);

        // A caret on the last visible line leaves no room under it.
        set_contents(*hint.edit, "a\nb\nc\nd\ne\nf\ng\nh");
        move_caret(*hint.edit, hint.edit.buffer.length);
        frame(*ui);
        frame(*ui);

        low := caret_popup(*ui, *hint.edit, *ui, (u: *UI_State) {
            for column(.{ gap = 2, padding = 6 }) {
                label("first row");
                label("second row");
                label("third row");
            }
        });

        frame(*ui);

        above := find_label(*ui, "first row");

        expect(above != null);
        expect(above.rect.y + above.rect.h <= hint.edit.caret_rect.y + 1);
        close_popup(low);
    } @test
}
