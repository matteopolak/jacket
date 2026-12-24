// Marks on whole lines of a `text_editor` (a gutter dot, a band behind the line), how they move with
// the text, and the gutter click. The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    DOT :: #run rgb(231, 17, 44);
    BAND :: #run rgb(12, 200, 7);

    Marked_App :: struct {
        edit: Text_Edit;
        clicks: [..] int;
        clickable: bool;
    }

    marked_build :: (app: *Marked_App) {
        options := Editor_Options.{ line_numbers = true };

        if app.clickable {
            options.on_gutter_click = .{ (data: *void, line: int) {
                array_add(*(cast(*Marked_App) data).clicks, line);
            }, app };
        }

        for column(.{ grow = 1 }) text_editor(*app.edit, options);
    }

    open_marked :: (app: *Marked_App, ui: *UI_State, text: string) {
        set_contents(*app.edit, text);
        mount(ui, app, marked_build);
        frame(ui);
    }

    // The rectangle painted in `color`, and how many there are.
    painted_line :: (ui: *UI_State, color: Color) -> UI_Rect, int {
        rect: UI_Rect;
        count := 0;

        for ui.draw.cmds {
            if it.kind != .RECT || it.color != color continue;

            rect = it.rect;
            count += 1;
        }

        return rect, count;
    }

    mouse_click :: (ui: *UI_State, x: float, y: float, button: Mouse_Button = .LEFT) {
        send_mouse_move(ui, x, y);
        send_mouse_down(ui, button);
        send_mouse_up(ui, button);
        frame(ui);
    }

    a_dot_is_drawn_in_the_gutter_and_a_band_across_the_line :: () {
        app: Marked_App;

        defer free(*app.edit);
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        open_marked(*app, *ui, "one\ntwo\nthree");
        set_line_marks(*app.edit, Line_Mark.[.{ line = 0, color = DOT }, .{ line = 1, color = BAND, kind = .BACKGROUND }]);
        frame(*ui);

        dot, dots := painted_line(*ui, DOT);
        band, bands := painted_line(*ui, BAND);
        node := find_role(*ui, .TEXT_EDITOR);

        expect(dots == 1 && bands == 1);
        expect(dot.w == dot.h && dot.x >= node.rect.x);
        expect(band.x == node.rect.x && band.w == node.rect.w);
        // The dot is on the first line, above the band of the second.
        expect(dot.y + dot.h <= band.y);
    } @test

    an_editor_without_marks_or_a_click_handler_has_the_gutter_it_had :: () {
        plain, clickable: Marked_App;

        defer free(*plain.edit);
        defer free(*clickable.edit);
        clickable.clickable = true;

        first := headless(.{ width = 300, height = 200 });
        second := headless(.{ width = 300, height = 200 });

        defer free(*first);
        defer free(*second);
        open_marked(*plain, *first, "one");
        open_marked(*clickable, *second, "one");

        // Marks that are taken away again leave nothing behind.
        set_line_marks(*plain.edit, Line_Mark.[.{ line = 0, color = DOT }]);
        frame(*first);
        set_line_marks(*plain.edit, Line_Mark.[]);
        frame(*first);

        // The caret of an untouched editor stands where its text starts.
        x1 := plain.edit.caret_rect.x;
        x2 := clickable.edit.caret_rect.x;

        expect(x2 > x1);
        expect(plain.edit.line_anchors == null);
    } @test

    marks_stay_with_their_text_when_lines_change :: () {
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "a\n    b\nc");
        set_line_marks(*edit, Line_Mark.[.{ line = 1, color = DOT }]);

        line :: (edit: *Text_Edit) -> int {
            return line_marks(edit)[0].line;
        }

        // A line added above.
        move_caret(*edit, 0);
        insert_text(*edit, "top\n");
        expect_equal(line(*edit), 2);

        // A line break typed at the start of the marked line, and before its first character.
        move_caret(*edit, 6);
        insert_text(*edit, "\n");
        expect_equal(line(*edit), 3);
        move_caret(*edit, 11);
        insert_text(*edit, "\n");
        expect_equal(line(*edit), 4);

        // Typing on the marked line, and breaking it after its start, leave the mark.
        move_caret(*edit, contents(*edit).count - 2);
        insert_text(*edit, "x\ny");
        expect_equal(line(*edit), 4);

        // A line removed above brings it back.
        move_caret(*edit, 0);
        move_caret(*edit, 4, true);
        delete_selection(*edit);
        expect_equal(line(*edit), 3);
    } @test

    a_click_in_the_gutter_names_the_line_and_keeps_the_caret :: () {
        app: Marked_App;

        defer {
            free(*app.edit);
            array_free(app.clicks);
        }

        app.clickable = true;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        open_marked(*app, *ui, "one\ntwo\nthree");
        node := find_role(*ui, .TEXT_EDITOR);

        set_line_marks(*app.edit, Line_Mark.[.{ line = 1, color = DOT }]);
        frame(*ui);

        dot, _ := painted_line(*ui, DOT);

        mouse_click(*ui, dot.x + dot.w / 2, dot.y + dot.h / 2);
        expect_equal(app.clicks.count, 1);
        expect_equal(app.clicks[0], 1);
        expect_equal(app.edit.cursor, 0);

        // Below the last line and with the right button there is nothing to name.
        mouse_click(*ui, node.rect.x + 4, node.rect.y + node.rect.h - 4);
        mouse_click(*ui, dot.x + 1, dot.y + 1, .RIGHT);
        expect_equal(app.clicks.count, 1);
    } @test

    a_mark_keeps_its_id_as_its_line_moves :: () {
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "one\ntwo\nthree");
        set_line_marks(*edit, Line_Mark.[.{ line = 2, color = DOT, id = 7 }, .{ line = 0, color = DOT, id = 3 }]);
        move_caret(*edit, 0);
        insert_text(*edit, "zero\n");

        marks := line_marks(*edit);

        expect(marks[0].line == 3 && marks[0].id == 7);
        expect(marks[1].line == 1 && marks[1].id == 3);
    } @test

    views_of_one_text_keep_their_own_marks :: () {
        owner, view: Text_Edit;

        defer free(*owner);
        set_contents(*owner, "one\ntwo");
        share_text(*view, *owner);
        set_line_marks(*view, Line_Mark.[.{ line = 1, color = DOT }]);
        move_caret(*owner, 0);
        insert_text(*owner, "zero\n");
        expect_equal(line_marks(*view)[0].line, 2);
        expect_equal(line_marks(*owner).count, 0);
        free(*view);

        // The view's watcher went with it.
        insert_text(*owner, "\n");
    } @test
}
