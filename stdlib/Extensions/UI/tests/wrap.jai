// A label with `wrap_width` breaks its text into lines within that width; a short text stays one line and shrink-wraps.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    LONG :: "unused procedure: it is never called, so it is not compiled into the program. Remove it, or call it from a procedure that main reaches";

    build_wrapped :: (text: *string) {
        for column(.{ padding = 10, align = .START }) {
            label(text.*, .{ wrap_width = 200 });
        }
    }

    start_wrapped :: (ui: *UI_State, text: *string) {
        ui.* = headless(.{ width = 600, height = 400, system_fonts = true });
        mount(ui, text, build_wrapped);
        frame(ui);
    }

    a_long_message_wraps_within_the_width :: () {
        ui: UI_State;
        text := LONG;

        start_wrapped(*ui, *text);
        defer free(*ui);

        node := find_role(*ui, .TEXT);
        line := font_metrics(*ui.text, node.text_style.font, node.text_style.size).line_height;

        expect(node.rect.w <= 200 + 0.01);
        expect(node.rect.h >= 3 * line - 0.01);
    } @test

    a_short_message_stays_one_line_and_shrink_wraps :: () {
        ui: UI_State;
        text := "Unused";

        start_wrapped(*ui, *text);
        defer free(*ui);

        node := find_role(*ui, .TEXT);
        line := font_metrics(*ui.text, node.text_style.font, node.text_style.size).line_height;

        expect(node.rect.h <= line + 0.01);
        expect(node.rect.w < 100);
        expect(node.rect.w >= shaped_width(*ui.text, text, node.text_style) - 0.01);
    } @test

    a_popup_with_a_wrapped_label_stays_inside_the_window :: () {
        ui: UI_State;
        text := LONG;

        ui = headless(.{ width = 300, height = 200, system_fonts = true });
        defer free(*ui);
        mount(*ui, *text, (text: *string) {
            button("Open");
        });
        frame(*ui);

        anchor := UI_Rect.{ 250, 150, 40, 20 };
        p := popup(*ui, anchor, *text, (text: *string) {
            label(text.*, .{ wrap_width = 240 });
        }, .{ placement = .BELOW, style = .{ padding = 8 } });

        frame(*ui);
        frame(*ui);

        rect := popup_node(p).rect;

        expect(rect.x >= 0 && rect.y >= 0);
        expect(rect.x + rect.w <= 300 + 0.01);
        expect(rect.y + rect.h <= 200 + 0.01);
    } @test
}
