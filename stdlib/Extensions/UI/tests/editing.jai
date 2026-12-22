// Text editing through the model and through the widget: typing, selection, movement by character,
// word and line, Unicode, undo, the clipboard and scrolling to keep the caret visible.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";

    Editor_App :: struct {
        edit: Text_Edit;
        changed: bool;
    }

    editor_build :: (app: *Editor_App) {
        for column() {
            text_editor(*app.edit, .{ line_numbers = true, on_change = handler(app, (a: *Editor_App) {
                a.changed = true;
            }) });
        }
    }

    type :: (ui: *UI_State, text: string) {
        send_text(ui, text);
        frame(ui);
    }

    press :: (ui: *UI_State, key: Key_Code, mods: Modifiers = .{}) {
        send_key(ui, key, mods);
        frame(ui);
    }

    focused_editor :: (ui: *UI_State) {
        click(ui, find_role(ui, .TEXT_EDITOR));
        frame(ui);
    }

    a_read_only_editor_is_not_changed_by_undo_or_redo :: () {
        app: Editor_App;

        defer free(*app.edit);
        set_contents(*app.edit, "");
        insert_text(*app.edit, "log line\n");
        ui := headless(.{ width = 400, height = 200 });

        defer free(*ui);
        mount(*ui, *app, (app: *Editor_App) {
            for column() text_editor(*app.edit, .{ read_only = true });
        });
        frame(*ui);
        focused_editor(*ui);

        command: Modifiers;

        #if OS == .MACOS command.super = true;
        else command.ctrl = true;

        press(*ui, cast(Key_Code) #char "Z", command);
        expect_equal(contents(*app.edit), "log line\n");

        // Something the program undid stays undone, too.
        require(undo_edit(*app.edit));
        press(*ui, cast(Key_Code) #char "Y", command);

        shifted := command;

        shifted.shift = true;
        press(*ui, cast(Key_Code) #char "Z", shifted);
        expect_equal(contents(*app.edit), "");
    } @test

    tab_fills_to_the_next_stop_by_characters :: () {
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "é");
        move_caret(*edit, 2);
        insert_tab(*edit, 4);
        expect_equal(contents(*edit), "é   ");

        // A selection is replaced, so the stop is counted from where it starts.
        set_contents(*edit, "abcdef");
        move_caret(*edit, 1);
        move_caret(*edit, 3, extend = true);
        insert_tab(*edit, 4);
        expect_equal(contents(*edit), "a   def");
    } @test

    a_caret_moved_into_a_character_stands_at_its_start :: () {
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "aé€");
        move_caret(*edit, 2);
        expect_equal(edit.cursor, 1);
        move_caret(*edit, 5, extend = true);
        expect_equal(edit.cursor, 3);
        expect_equal(edit.anchor, 1);
        insert_text(*edit, "x");
        expect_equal(contents(*edit), "ax€");
    } @test

    vertical_movement_after_undo_starts_from_the_restored_column :: () {
        ui := headless(.{ width = 400, height = 200 });
        edit: Text_Edit;

        defer free(*ui);
        defer free(*edit);
        set_contents(*edit, "a long first line\nsecond long line\nthird long line");
        insert_text(*edit, "x"); // at the start, where undo puts the caret back
        move_caret(*edit, 10);
        handle_key(*ui, *edit, .{ kind = .KEY, key = .ARROW_DOWN }, .{}, .{}, 10);
        undo_edit(*edit);
        handle_key(*ui, *edit, .{ kind = .KEY, key = .ARROW_DOWN }, .{}, .{}, 10);

        line, column := caret_position(*edit);

        expect_equal(line, 1);
        expect_equal(column, 0);
    } @test

    each_byte_that_is_no_utf8_is_a_character_of_its_own :: () {
        edit: Text_Edit;

        defer free(*edit);
        set_contents(*edit, "caf\xe9 au");
        move_caret(*edit, 3);
        move_by(*edit, .CHARACTER, 1);
        expect_equal(edit.cursor, 4);
        move_by(*edit, .CHARACTER, -1);
        expect_equal(edit.cursor, 3);

        // A lead byte with no continuation, and continuation bytes with no lead.
        set_contents(*edit, "\xe6b");
        move_caret(*edit, 0);
        delete_by(*edit, .CHARACTER, 1);
        expect_equal(contents(*edit), "b");

        set_contents(*edit, "a\x80\x80z");
        move_caret(*edit, 4);

        for want: int.[3, 2, 1, 0] {
            move_by(*edit, .CHARACTER, -1);
            expect_equal(edit.cursor, want);
        }

        for want: int.[1, 2, 3, 4] {
            move_by(*edit, .CHARACTER, 1);
            expect_equal(edit.cursor, want);
        }

        // A word step gets past them too.
        set_contents(*edit, "\xe9\xe9 word");
        move_caret(*edit, 0);
        move_by(*edit, .WORD, 1);
        expect(edit.cursor > 0);
    } @test

    typing_edits_the_focused_editor :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        // Without focus, typing does nothing.
        type(*ui, "ignored");
        expect_equal(app.edit.buffer.length, 0);

        focused_editor(*ui);
        type(*ui, "hello");
        press(*ui, .ENTER);
        type(*ui, "world");

        expect_equal(contents(*app.edit), "hello\nworld");
        expect(app.changed);
        line, column := caret_position(*app.edit);

        expect_equal(line, 1);
        expect_equal(column, 5);
    } @test

    movement_by_character_word_and_line :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        set_contents(*app.edit, "alpha beta\n  gamma delta");
        focused_editor(*ui);

        // Clicking placed the caret somewhere; start from the top.
        move_caret(*app.edit, 0);

        press(*ui, .ARROW_RIGHT);
        expect_equal(app.edit.cursor, 1);

        word := Modifiers.{ ctrl = true, alt = true };

        press(*ui, .ARROW_RIGHT, word);
        expect_equal(app.edit.cursor, 5);
        press(*ui, .ARROW_RIGHT, word);
        expect_equal(app.edit.cursor, 10);

        // Down keeps the column; End and Home go to the ends of the line.
        press(*ui, .ARROW_DOWN);
        line, _ := caret_position(*app.edit);

        expect_equal(line, 1);
        press(*ui, .END);
        expect_equal(app.edit.cursor, app.edit.buffer.length);
        press(*ui, .HOME);
        expect_equal(app.edit.cursor, 13); // after the leading blanks first
        press(*ui, .HOME);
        expect_equal(app.edit.cursor, 11);

        // Right at the end of a line wraps to the next one.
        move_caret(*app.edit, 10);
        press(*ui, .ARROW_RIGHT);
        expect_equal(app.edit.cursor, 11);
    } @test

    selection_and_replacement :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        set_contents(*app.edit, "one two three");
        focused_editor(*ui);
        move_caret(*app.edit, 4);

        shift := Modifiers.{ shift = true };

        press(*ui, .ARROW_RIGHT, shift);
        press(*ui, .ARROW_RIGHT, shift);
        press(*ui, .ARROW_RIGHT, shift);
        expect_equal(selected_text(*app.edit), "two");

        type(*ui, "2");
        expect_equal(contents(*app.edit), "one 2 three");

        press(*ui, .BACKSPACE);
        expect_equal(contents(*app.edit), "one  three");

        // Cmd or Ctrl+A selects everything and typing replaces it.
        command := Modifiers.{ ctrl = true, super = true };

        press(*ui, cast(Key_Code) #char "A", command);
        expect_equal(selected_text(*app.edit), "one  three");
        type(*ui, "x");
        expect_equal(contents(*app.edit), "x");
    } @test

    unicode_is_moved_and_deleted_by_grapheme :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        // a, e with a combining accent, a flag, b.
        set_contents(*app.edit, "aé🇩🇪b");
        focused_editor(*ui);
        move_caret(*app.edit, 0);

        press(*ui, .ARROW_RIGHT);
        expect_equal(app.edit.cursor, 1);
        press(*ui, .ARROW_RIGHT);
        expect_equal(app.edit.cursor, 4);
        press(*ui, .ARROW_RIGHT);
        expect_equal(app.edit.cursor, 12);

        press(*ui, .BACKSPACE);
        expect_equal(contents(*app.edit), "aéb");
        press(*ui, .BACKSPACE);
        expect_equal(contents(*app.edit), "ab");
    } @test

    undo_and_redo_follow_the_typing :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        focused_editor(*ui);
        type(*ui, "abc");
        press(*ui, .ARROW_LEFT);
        type(*ui, "X");
        expect_equal(contents(*app.edit), "abXc");

        command := Modifiers.{ ctrl = true, super = true };
        z := cast(Key_Code) #char "Z";

        press(*ui, z, command);
        expect_equal(contents(*app.edit), "abc");
        press(*ui, z, command);
        expect_equal(contents(*app.edit), "");

        press(*ui, z, .{ ctrl = true, super = true, shift = true });
        expect_equal(contents(*app.edit), "abc");
    } @test

    enter_keeps_indentation :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        set_contents(*app.edit, "    indented");
        focused_editor(*ui);
        move_caret(*app.edit, 12);
        press(*ui, .ENTER);
        type(*ui, "next");
        expect_equal(contents(*app.edit), "    indented\n    next");

        press(*ui, .TAB);
        expect_equal(contents(*app.edit), "    indented\n    next    ");
    } @test

    clipboard_copy_cut_and_paste :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        ui.hooks.clipboard_set = test_clipboard_set;
        ui.hooks.clipboard_get = test_clipboard_get;

        defer {
            free(test_clipboard.data);
            test_clipboard = "";
        }

        set_contents(*app.edit, "copy me");
        focused_editor(*ui);
        select_all(*app.edit);

        command := Modifiers.{ ctrl = true, super = true };

        press(*ui, cast(Key_Code) #char "X", command);
        expect_equal(test_clipboard, "copy me");
        expect_equal(contents(*app.edit), "");

        press(*ui, cast(Key_Code) #char "V", command);
        press(*ui, cast(Key_Code) #char "V", command);
        expect_equal(contents(*app.edit), "copy mecopy me");
    } @test

    the_view_scrolls_to_keep_the_caret_visible :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        builder: String_Builder;
        for 0..99 print_to_builder(*builder, "line %\n", it);

        set_contents(*app.edit, builder_to_string(*builder,, temp));

        focused_editor(*ui);
        move_caret(*app.edit, 0);
        frame(*ui);
        expect_equal(app.edit.scroll_y, 0.0);

        press(*ui, .ARROW_DOWN, .{ super = true });
        press(*ui, .PAGE_DOWN);
        press(*ui, .PAGE_DOWN);

        // The caret's line is inside the 100 point viewport (the theme's code size at 1.25 line height).
        line, _ := caret_position(*app.edit);
        height := default_theme().mono_size * 1.25;
        top := line * height;

        expect(app.edit.scroll_y > 0);
        expect(top >= app.edit.scroll_y - 0.01);
        expect(top + height <= app.edit.scroll_y + 100.01);
    } @test

    test_clipboard: string;

    test_clipboard_set :: (text: string) {
        free(test_clipboard.data);
        test_clipboard = copy_string(text);
    }

    test_clipboard_get :: () -> string {
        return test_clipboard;
    }
}

#if OS != .WASM {
    WT :: #import "Window_Type";

    // An event as a window system reports it.
    deliver :: (ui: *UI_State, type: Event_Type, key: Key_Code, down: bool, shift: bool, character: u32 = 0) {
        event: Event;
        event.type = type;
        event.key_code = key;
        event.key_pressed = cast(u32) down;
        event.shift_pressed = shift;
        event.utf32 = character;
        event.window = WT.INVALID_WINDOW;
        route_event(ui, event);
    }

    shift_click_extends_and_a_later_plain_click_does_not :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);
        set_contents(*app.edit, "hello world");
        focused_editor(*ui);
        move_caret(*app.edit, 0);
        node := find_role(*ui, .TEXT_EDITOR);
        at := text_range_rect(*ui, node, 8, 9);

        send_mouse_move(*ui, at.x + 1, at.y + 2);

        // X11 reports a Shift press with the state from before it; the button's state has it.
        ui.now += 2;
        deliver(*ui, .KEYBOARD, .SHIFT, true, false);
        deliver(*ui, .KEYBOARD, .MOUSE_BUTTON_LEFT, true, true);
        deliver(*ui, .KEYBOARD, .MOUSE_BUTTON_LEFT, false, true);
        frame(*ui);
        start, end := selection_range(*app.edit);

        expect_equal(start, 0);
        expect_equal(end, 8);

        // Typing a capital leaves no Shift behind for the next click.
        ui.now += 2;
        deliver(*ui, .KEYBOARD, cast(Key_Code) #char "H", true, true);
        deliver(*ui, .TEXT_INPUT, .UNKNOWN, false, true, #char "H");
        frame(*ui);
        move_caret(*app.edit, 0);
        at = text_range_rect(*ui, node, 3, 4);
        send_mouse_move(*ui, at.x + 1, at.y + 2);
        deliver(*ui, .KEYBOARD, .MOUSE_BUTTON_LEFT, true, false);
        deliver(*ui, .KEYBOARD, .MOUSE_BUTTON_LEFT, false, false);
        frame(*ui);
        start, end = selection_range(*app.edit);
        expect_equal(start, 3);
        expect_equal(end, 3);
    } @test
}

#if OS != .WASM {
    focus_leaves_an_editor_between_frames :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);
        focused_editor(*ui);
        send_composition(*ui, "abc");
        frame(*ui);

        focus_node(*ui, null);

        expect(ui.focus == null);
        expect(!app.edit.composing);
        frame(*ui);
    } @test
}

#if OS != .WASM {
    horizontal_scroll_reaches_the_end_of_the_widest_line :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);

        // The first line is the widest; the second has more bytes.
        builder: String_Builder;
        for 1..400 append(*builder, "i");

        append(*builder, "\n");
        for 1..150 append(*builder, "\u65e5");

        set_contents(*app.edit, builder_to_string(*builder,, temp));
        frame(*ui);

        node := find_role(*ui, .TEXT_EDITOR);

        send_mouse_move(*ui, 100, 30);
        send_scroll(*ui, 100000, 0);
        frame(*ui);

        end := text_range_rect(*ui, node, 400, 400);

        expect(end.x <= node.rect.x + node.rect.w, tprint("the line ends at %, past the editor's edge %", end.x, node.rect.x + node.rect.w));

        // A line that shrinks, or goes, gives up its width.
        move_caret(*app.edit, 0);
        move_caret(*app.edit, 401, extend = true);
        delete_selection(*app.edit);
        frame(*ui);
        send_scroll(*ui, 100000, 0);
        frame(*ui);

        end = text_range_rect(*ui, node, 450, 450);
        expect(end.x <= node.rect.x + node.rect.w && end.x > node.rect.x + node.rect.w - 40, tprint("the remaining line ends at %", end.x));
    } @test
}

#if OS != .WASM {
    window_focus :: (ui: *UI_State, type: type_of(Event.window_event_type)) {
        event: Event;
        event.type = .WINDOW;
        event.window_event_type = type;
        event.window = WT.INVALID_WINDOW;
        route_event(ui, event);
        frame(ui);
    }

    typing_resumes_after_the_window_comes_back :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);
        focused_editor(*ui);
        send_composition(*ui, "kana");
        frame(*ui);

        window_focus(*ui, .LOST_FOCUS);
        expect(!app.edit.composing);
        expect(!ui.ime_active);

        window_focus(*ui, .GAINED_FOCUS);
        type(*ui, "x");
        expect_equal(contents(*app.edit), "x");
        expect(ui.ime_active);
    } @test
}

#if OS != .WASM && OS != .MACOS {
    // Windows reports AltGr as Ctrl+Alt, and the character it types follows as text.
    altgr_types_and_runs_no_shortcut :: () {
        app: Editor_App;

        defer free(*app.edit);
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *app, editor_build);
        frame(*ui);
        set_contents(*app.edit, "a long document");
        focused_editor(*ui);
        move_caret(*app.edit, 15);

        press(*ui, cast(Key_Code) #char "A", .{ ctrl = true, alt = true });
        type(*ui, "\u0105");

        expect_equal(contents(*app.edit), "a long document\u0105");
    } @test
}

#if OS != .WASM {
    malformed_text_hit_testing_progresses :: () {
        ui := headless();
        defer free(*ui);
        assert(index_at_x(*ui.text, "a\xFFb", .{ size = 10 }, 1000) == 3);
    } @test
}
