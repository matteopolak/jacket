// The code editor's scrollbars: a thumb sized to the visible part, shown while scrolling or hovering, taken and dragged,
// paged by the track, and ticked at the lines of diagnostics.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";
    #import "Extensions/Text_Buffer";

    lines_of_text :: (count: int, width: int = 0) -> string {
        b: String_Builder;

        for 0..count - 1 {
            print(*b, "line %", it);
            for 1..width append(*b, "x");
            append(*b, "\n");
        }

        return builder_to_string(*b);
    }

    // The vertical or horizontal thumb the last frame drew over `node`, or a zero rectangle.
    thumb_of :: (ui: *UI_State, node: *Node, vertical: bool) -> UI_Rect {
        for ui.draw.cmds {
            if it.kind != .RECT || it.radius <= 0 continue;

            if vertical && it.rect.w <= SCROLLBAR_THICK + 0.1 && it.rect.h >= SCROLLBAR_MIN_THUMB && it.rect.x > node.rect.x + node.rect.w - SCROLLBAR_ZONE return it.rect;
            if !vertical && it.rect.h <= SCROLLBAR_THICK + 0.1 && it.rect.w >= SCROLLBAR_MIN_THUMB && it.rect.y > node.rect.y + node.rect.h - SCROLLBAR_ZONE return it.rect;
        }

        return .{};
    }

    // Moves the pointer onto a bar's strip, which shows the bar: a bar is hidden until the view moves or the pointer is on it.
    reveal :: (ui: *UI_State, node: *Node, vertical: bool) {
        if vertical send_mouse_move(ui, node.rect.x + node.rect.w - 4, node.rect.y + 4);
        else send_mouse_move(ui, node.rect.x + 4, node.rect.y + node.rect.h - 4);

        frame(ui);
    }

    Bars :: struct {
        edit: Text_Edit;
    }

    mount_editor :: (ui: *UI_State, bars: *Bars, text: string) {
        set_contents(*bars.edit, text);
        mount(ui, bars, (b: *Bars) {
            for column() text_editor(*b.edit, .{ line_numbers = true });
        });
        frame(ui);
        frame(ui);
    }

    the_thumb_is_the_visible_fraction_and_follows_the_view :: () {
        bars: Bars;

        defer free(*bars.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        text := lines_of_text(200);

        defer free(text.data);
        mount_editor(*ui, *bars, text);

        node := find_role(*ui, .TEXT_EDITOR);

        reveal(*ui, node, true);
        thumb := thumb_of(*ui, node, true);
        line := node.line_height;
        content := 200 * line;

        expect(thumb.h > 0, "a long text has a thumb");
        expect(abs(thumb.h - max((node.rect.h - 8) * node.rect.h / content, SCROLLBAR_MIN_THUMB)) < 1, "the thumb is the visible share of the track");
        expect(thumb.x + thumb.w <= node.rect.x + node.rect.w);

        send_mouse_move(*ui, node.rect.x + 40, node.rect.y + 40);
        send_scroll(*ui, 0, content / 2);
        frame(*ui);
        moved := thumb_of(*ui, node, true);

        expect(moved.y > thumb.y + 20, "the thumb follows the scroll");

        short: Bars;

        defer free(*short.edit);
        short_ui := headless(.{ width = 300, height = 200 });

        defer free(*short_ui);
        mount_editor(*short_ui, *short, "one\ntwo\n");
        expect_equal(thumb_of(*short_ui, find_role(*short_ui, .TEXT_EDITOR), true).h, 0.0);
    } @test

    the_thumb_fades_after_a_pause_and_returns_under_the_pointer :: () {
        bars: Bars;

        defer free(*bars.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        text := lines_of_text(200);

        defer free(text.data);
        mount_editor(*ui, *bars, text);

        node := find_role(*ui, .TEXT_EDITOR);

        send_mouse_move(*ui, node.rect.x + 40, node.rect.y + 40);
        send_scroll(*ui, 0, 50);
        frame(*ui);
        expect(thumb_of(*ui, node, true).h > 0, "scrolling shows it");

        for 1..40 {
            ui.now += 0.1;
            frame(*ui);
        }

        expect_equal(thumb_of(*ui, node, true).h, 0.0);

        send_mouse_move(*ui, node.rect.x + node.rect.w - 4, node.rect.y + 60);
        frame(*ui);
        expect(thumb_of(*ui, node, true).h > 0, "the pointer on the bar shows it");

        send_mouse_move(*ui, node.rect.x + 40, node.rect.y + 40);
        frame(*ui);

        for 1..40 {
            ui.now += 0.1;
            frame(*ui);
        }

        expect_equal(thumb_of(*ui, node, true).h, 0.0);
    } @test

    dragging_the_thumb_scrolls_and_the_track_pages :: () {
        bars: Bars;

        defer free(*bars.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        text := lines_of_text(200);

        defer free(text.data);
        mount_editor(*ui, *bars, text);

        node := find_role(*ui, .TEXT_EDITOR);
        line := node.line_height;
        content := 200 * line;

        reveal(*ui, node, true);
        thumb := thumb_of(*ui, node, true);
        x := thumb.x + thumb.w / 2;

        // The track below the thumb moves the view by a page.
        send_mouse_move(*ui, x, thumb.y + thumb.h + 20);
        send_mouse_down(*ui);
        send_mouse_up(*ui);
        frame(*ui);
        page := max(node.rect.h - line, line);

        expect_equal(bars.edit.scroll_y, page);
        expect_equal(bars.edit.cursor, 0, "the press on the bar placed no caret");

        // Taking the thumb and moving it half the track scrolls half the text.
        frame(*ui);
        thumb = thumb_of(*ui, node, true);
        send_mouse_move(*ui, x, thumb.y + thumb.h / 2);
        send_mouse_down(*ui);
        frame(*ui);

        track := node.rect.h - 2 * SCROLLBAR_END - thumb.h;

        send_mouse_move(*ui, x, thumb.y + thumb.h / 2 + track / 2);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        before := page;

        expect(bars.edit.scroll_y > before + (content - node.rect.h) / 4, "the thumb drags the view with it");

        send_mouse_move(*ui, x, node.rect.y + node.rect.h + 500);
        send_mouse_down(*ui);
        send_mouse_move(*ui, x, node.rect.y + node.rect.h + 900);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);
        expect(bars.edit.scroll_y <= content - node.rect.h + 0.01, "it stops at the end of the text");
    } @test

    a_long_line_gets_a_horizontal_thumb :: () {
        bars: Bars;

        defer free(*bars.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        text := lines_of_text(3, 400);

        defer free(text.data);
        mount_editor(*ui, *bars, text);

        node := find_role(*ui, .TEXT_EDITOR);

        reveal(*ui, node, false);
        horizontal := thumb_of(*ui, node, false);

        expect(horizontal.w > 0, "a line wider than the view has a thumb");
        expect_equal(thumb_of(*ui, node, true).h, 0.0);

        send_mouse_move(*ui, node.rect.x + 80, node.rect.y + 20);
        send_scroll(*ui, 100000, 0);
        frame(*ui);
        expect(bars.edit.scroll_x > 0 && bars.edit.scroll_x < 100000, "horizontal scrolling stops at the longest line");
        expect(thumb_of(*ui, node, false).x > horizontal.x);
    } @test

    diagnostics_leave_a_tick_on_the_bar_after_it_fades :: () {
        bars: Bars;

        defer free(*bars.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        text := lines_of_text(200);

        defer free(text.data);
        mount_editor(*ui, *bars, text);

        node := find_role(*ui, .TEXT_EDITOR);
        at := line_start(*bars.edit.buffer, 100);

        set_marks(*bars.edit, .[.{ start = at, end = at + 4, color = rgb(220, 40, 40), underline = true }]);

        for 1..40 {
            ui.now += 0.1;
            frame(*ui);
        }

        expect_equal(thumb_of(*ui, node, true).h, 0.0);

        ticks := 0;

        for ui.draw.cmds {
            if it.kind == .RECT && it.rect.w == 3 && it.rect.h == 2 && it.rect.x > node.rect.x + node.rect.w - SCROLLBAR_ZONE {
                ticks += 1;
                expect(abs((it.rect.y - node.rect.y) / node.rect.h - 0.5) < 0.05, "the tick sits at the diagnostic's share of the text");
            }
        }

        expect_equal(ticks, 1);
    } @test

    scroll_containers_and_lists_share_the_interactive_bar :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);
        list: *Node;

        mount(*ui, *list, (l: **Node) {
            l.* = virtual_list(l, (l: **Node) -> int {
                return 100;
            }, (l: **Node, item: *Each_Item) {
                label(tprint("row %", item.key));
            }, .{ row_height = 20 });
        });
        frame(*ui);

        expect_equal(thumb_of(*ui, list, true).h, 0.0, "a list at rest shows no thumb");

        send_mouse_move(*ui, 50, 50);
        send_scroll(*ui, 0, 40);
        frame(*ui);

        thumb := thumb_of(*ui, list, true);

        expect(thumb.h > 0, "scrolling shows it");

        for 1..40 {
            ui.now += 0.1;
            frame(*ui);
        }

        expect_equal(thumb_of(*ui, list, true).h, 0.0);
        expect(!needs_frame(*ui), "a faded bar leaves the app idle");

        // The pointer on the strip shows it again, and pressing the track pages the list.
        x := list.rect.x + list.rect.w - 4;

        send_mouse_move(*ui, x, 90);
        frame(*ui);
        thumb = thumb_of(*ui, list, true);
        expect(thumb.h > 0, "the pointer on the bar shows it");

        before := list.scroll_y;

        send_mouse_down(*ui);
        send_mouse_up(*ui);
        frame(*ui);
        expect(list.scroll_y > before + 20, "a press on the track pages the list");
        expect(find_label(*ui, "row 0") == null || list.scroll_y > 0);

        // A held thumb drags the list with the pointer, also past the end of the bar.
        frame(*ui);
        thumb = thumb_of(*ui, list, true);
        send_mouse_move(*ui, x, thumb.y + thumb.h / 2);
        send_mouse_down(*ui);
        frame(*ui);
        send_mouse_move(*ui, x, 5000);
        frame(*ui);
        send_mouse_up(*ui);
        frame(*ui);
        expect(abs(list.scroll_y - (list.content.y - list.rect.h)) < 0.5, "the thumb drags to the end");
    } @test
}
