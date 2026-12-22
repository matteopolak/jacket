// One rule scrolls every widget: precise deltas move the content by those points, a mouse wheel notch by three lines.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    long_text :: () -> string {
        b: String_Builder;

        for 0..199 print(*b, "line %\n", it);

        return builder_to_string(*b);
    }

    the_editor_scrolls_by_points_and_by_notches :: () {
        edit: Text_Edit;

        defer free(*edit);
        text := long_text();

        defer free(text.data);
        set_contents(*edit, text);

        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        mount(*ui, *edit, (e: *Text_Edit) {
            for column() text_editor(e, .{ line_numbers = true });
        });
        frame(*ui);

        node := find_role(*ui, .TEXT_EDITOR);
        line := node.line_height;

        expect(line > 0, "the editor says how tall its lines are");

        send_mouse_move(*ui, node.rect.x + 40, node.rect.y + 40);
        send_scroll(*ui, 0, 7.5);
        frame(*ui);
        expect_equal(edit.scroll_y, 7.5);

        send_wheel(*ui, 0, 1);
        frame(*ui);
        expect_equal(edit.scroll_y, 7.5 + 3 * line);

        send_wheel(*ui, 0, -1);
        frame(*ui);
        expect_equal(edit.scroll_y, 7.5);
    } @test

    a_scroll_container_scrolls_three_lines_of_the_interface_font_per_notch :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for scroll(.{ height = 100 }) {
                for 0..59 label(tprint("line %", it));
            }
        });
        frame(*ui);

        node := find_role(*ui, .SCROLL);
        line := font_metrics(*ui.text, .SANS, default_theme().font_size).line_height;

        send_mouse_move(*ui, 50, 50);
        send_wheel(*ui, 0, 1);
        frame(*ui);
        expect_equal(node.scroll_y, 3 * line);

        send_scroll(*ui, 0, 2);
        frame(*ui);
        expect_equal(node.scroll_y, 3 * line + 2);
    } @test

    a_list_scrolls_three_rows_per_notch :: () {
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

        send_mouse_move(*ui, 50, 50);
        send_wheel(*ui, 0, 2);
        frame(*ui);
        expect_equal(list.scroll_y, 120.0);
    } @test

    a_list_of_measured_rows_scrolls_three_real_rows_per_notch :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);
        list: *Node;

        mount(*ui, *list, (l: **Node) {
            l.* = virtual_list(l, (l: **Node) -> int {
                return 100;
            }, (l: **Node, item: *Each_Item) {
                for row(.{ height = 40 }) label(tprint("row %", item.key));
            }, .{});
        });
        frame(*ui);
        frame(*ui);

        tall := 40.0;

        expect(tall > 0);

        send_mouse_move(*ui, 50, 50);
        send_wheel(*ui, 0, 1);
        frame(*ui);
        expect(abs(list.scroll_y - 3 * tall) < 0.5, "a notch is three rows, not three lines of text");
    } @test
}
