// Layout and interaction without a window: the tree is built by ordinary procedures, laid out with
// fixed-width synthetic fonts (every character is 0.6 of the font size wide), and driven by queued
// input. Nothing here needs a GPU or a font file.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    S :: #import "String";

    Counter :: struct {
        count: *Signal(int);
    }

    counter_build :: (app: *Counter) {
        app.count = signal(0);

        for column(.{ gap = 8, padding = 16 }) {
            label(app, (a: *Counter) -> string {
                return tprint("Clicked % times", get(a.count));
            });
            button("Click me", .{ on_click = handler(app, (a: *Counter) {
                set(a.count, peek(a.count) + 1);
            }) });
            show(app, (a: *Counter) -> bool {
                return get(a.count) > 0;
            }, (a: *Counter) {
                button("Reset", .{ on_click = handler(a, (a: *Counter) {
                    set(a.count, 0);
                }) });
            });
        }
    }

    a_button_click_reaches_the_app :: () {
        app: Counter;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *app, counter_build);
        frame(*ui);
        expect_equal(peek(app.count), 0);
        expect(find_label(*ui, "Reset") == null);

        click(*ui, find_label(*ui, "Click me"));
        frame(*ui);
        expect_equal(peek(app.count), 1);
        expect_equal(find_role(*ui, .TEXT, 0).text, "Clicked 1 times");
        expect(find_label(*ui, "Reset") != null);

        click(*ui, find_label(*ui, "Reset"));
        frame(*ui);
        expect_equal(peek(app.count), 0);
        expect(find_label(*ui, "Reset") == null);
    } @test

    queued_input_shows_when_the_frame_returns :: () {
        app: Counter;
        ui := headless(.{ width = 320, height = 200 });

        defer free(*ui);

        mount(*ui, *app, counter_build);
        frame(*ui);

        // The label is declared above the button that reacts, yet it already reads the new count.
        click(*ui, find_label(*ui, "Click me"));
        frame(*ui);
        expect_equal(find_role(*ui, .TEXT, 0).text, "Clicked 1 times");

        // One click is one count.
        click(*ui, find_label(*ui, "Click me"));
        frame(*ui);
        expect_equal(peek(app.count), 2);
        expect_equal(find_role(*ui, .TEXT, 0).text, "Clicked 2 times");

        // A frame with no input changes nothing.
        frame(*ui);
        expect_equal(peek(app.count), 2);
    } @test

    columns_stack_children_with_gaps_and_padding :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        app: Counter;

        mount(*ui, *app, counter_build);
        frame(*ui);

        label_node := find_role(*ui, .TEXT, 0);
        button_node := find_label(*ui, "Click me");

        // 13 point text: 13 * 1.25 = 16.25 high, "Clicked 0 times" is 15 characters of 7.8 points.
        expect_equal(label_node.rect.x, 16.0);
        expect_equal(label_node.rect.y, 16.0);
        expect_near(label_node.rect.h, 16.25, 0.01);
        expect_near(button_node.rect.y, 16.0 + 16.25 + 8.0, 0.01);
        expect_near(label_node.rect.w, 168.0, 0.01);
    } @test

    grow_shares_leftover_space :: () {
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);

        build :: (app: *int) {
            for row(.{ gap = 10 }) {
                spacer(1);
                label("fixed", .{});
                spacer(3);
            }
        }

        dummy := 0;

        mount(*ui, *dummy, build);
        frame(*ui);

        first := find_role(*ui, .GROUP, 2);
        text := find_role(*ui, .TEXT, 0);
        last := find_role(*ui, .GROUP, 3);

        // 300 - 5 chars * 7.8 - 2 gaps of 10 = 241 shared 1 to 3.
        expect_near(first.rect.w, 60.25, 0.01);
        expect_near(last.rect.w, 180.75, 0.01);
        expect_near(text.rect.x, 70.25, 0.01);
    } @test

    a_child_that_grows_shrinks_no_further_than_its_minimum :: () {
        ui := headless(.{ width = 100, height = 40 });

        defer free(*ui);

        build :: (app: *int) {
            for column() {
                for column(.{ height = 30 }) {}

                for column(.{ grow = 1, min_height = 16 }) {
                    for 1..5 label("row", .{});
                }

                for column(.{ height = 10 }) {}
            }
        }

        dummy := 0;

        mount(*ui, *dummy, build);
        frame(*ui);

        rows := find_role(*ui, .TEXT, 0).parent;

        // Five rows are higher than the 40 there are; the column of them gives way down to its minimum.
        expect_equal(rows.rect.h, 16.0);
    } @test

    scroll_containers_clip_and_scroll :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        build :: (app: *int) {
            for scroll(.{ grow = 1 }) {
                for i: 0..19 label(tprint("row %", i));
            }
        }

        dummy := 0;

        mount(*ui, *dummy, build);
        frame(*ui);

        viewport := find_role(*ui, .SCROLL, 0);

        expect_near(viewport.rect.h, 100.0, 0.01);
        expect_near(viewport.content.y, 20 * 16.25, 0.01);
        expect_equal(find(*ui, .{ text = "row 0" }).rect.y, 0.0);

        send_mouse_move(*ui, 50, 50);
        send_scroll(*ui, 0, 35);
        frame(*ui);

        expect_near(find(*ui, .{ text = "row 0" }).rect.y, -35.0, 0.01);

        // Scrolling stops at the end of the content.
        send_scroll(*ui, 0, 100000);
        frame(*ui);
        expect_near(find(*ui, .{ text = "row 19" }).rect.y + 16.25, 100.0, 0.01);
    } @test

    the_wheel_passes_over_rows_with_their_own_input :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        build :: (wheels: *int) {
            for scroll(.{ grow = 1 }) {
                for 0..19 {
                    row := widget(.LEAF, .BUTTON, .{ height = 20 });
                    row.on_input = .{ (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
                        count := cast(*int) data;
                        if event.kind == .SCROLL count.* += 1;
                    }, wheels };
                }
            }
        }

        wheels := 0;

        mount(*ui, *wheels, build);
        frame(*ui);

        // The rows handle clicks and keys, not the wheel: it scrolls the list under them.
        send_mouse_move(*ui, 50, 50);
        send_scroll(*ui, 0, 30);
        frame(*ui);
        expect_equal(find_role(*ui, .SCROLL, 0).scroll_y, 30.0);
        expect_equal(wheels, 0);
    } @test

    an_inner_list_at_its_end_scrolls_the_page :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        build :: (app: *int) {
            for scroll(.{ grow = 1 }) {
                for scroll(.{ height = 60 }) {
                    for i: 0..9 label(tprint("inner %", i));
                }

                for i: 0..19 label(tprint("outer %", i));
            }
        }

        dummy := 0;

        mount(*ui, *dummy, build);
        frame(*ui);

        page := find_role(*ui, .SCROLL, 0);
        list := find_role(*ui, .SCROLL, 1);

        send_mouse_move(*ui, 50, 30);
        send_scroll(*ui, 0, 1000);
        frame(*ui);
        expect(list.scroll_y > 0);
        expect_equal(page.scroll_y, 0.0);

        // The list has nowhere left to go, so the next notch moves the page.
        send_scroll(*ui, 0, 20);
        frame(*ui);
        expect_equal(page.scroll_y, 20.0);
    } @test

    layout_dump_lists_the_tree :: (t: *Test) {
        ui := headless(.{ width = 200, height = 60 });

        defer free(*ui);

        app: Counter;

        mount(*ui, *app, counter_build);
        frame(*ui);
        expect_snapshot(t, layout_dump(*ui));
    } @test

    split_panes_follow_the_divider_position :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        Panes :: struct {
            position: *Signal(float);
        }

        build :: (panes: *Panes) {
            panes.position = signal(100.0);

            for pane: split(.HORIZONTAL, panes.position) {
                if pane == 0 label("left");
                else label("right");
            }
        }

        panes: Panes;

        mount(*ui, *panes, build);
        frame(*ui);

        expect_near(find(*ui, .{ text = "left" }).rect.w, 100.0, 0.01);
        bar := default_theme().divider_size;

        expect_near(find(*ui, .{ text = "right" }).rect.x, 100.0 + bar, 0.01);

        set(panes.position, 150.0);
        frame(*ui);
        expect_near(find(*ui, .{ text = "right" }).rect.x, 150.0 + bar, 0.01);
    } @test

    dragging_the_divider_moves_it :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        Panes :: struct {
            position: *Signal(float);
        }

        build :: (panes: *Panes) {
            panes.position = signal(100.0);

            for pane: split(.HORIZONTAL, panes.position) {
                if pane == 0 label("left");
                else label("right");
            }
        }

        panes: Panes;

        mount(*ui, *panes, build);
        frame(*ui);

        divider := find_role(*ui, .SEPARATOR);

        // The pointer keeps its place on the bar: the middle of the bar lands at the pointer.
        half := floor(default_theme().divider_size / 2);

        send_mouse_move(*ui, divider.rect.x + half, 50);
        send_mouse_down(*ui);
        send_mouse_move(*ui, 200 + half, 50);
        send_mouse_up(*ui);
        frame(*ui);

        expect_near(peek(panes.position), 200.0, 0.01);
        expect_near(find(*ui, .{ text = "left" }).rect.w, 200.0, 0.01);
    } @test

    Warnings :: struct {
        messages: [..] string;
    }

    collect_warning :: (message: string, data: *void, info: Log_Info) {
        warnings := cast(*Warnings) data;
        array_add(*warnings.messages, copy_string(message));
    }

    Squeezed :: struct {
        edit: Text_Edit;
    }

    squeezed_build :: (app: *Squeezed) {
        for column() {
            for column() {
                text_editor(*app.edit, .{ placeholder = "main-editor" });
            }
        }
    }

    a_focusable_with_no_room_is_reported_once_with_its_label :: () {
        app: Squeezed;
        warnings: Warnings;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*app.edit);
            for warnings.messages free(it);
            array_free(warnings.messages);
        }

        captured := context;
        captured.logger = collect_warning;
        captured.logger_data = *warnings;

        push_context captured {
            mount(*ui, *app, squeezed_build);
            frame(*ui);
            frame(*ui);
            frame(*ui);
        }

        editor := find_role(*ui, .TEXT_EDITOR);

        expect(editor != null && editor.rect.h == 0);
        expect_equal(warnings.messages.count, 1);
        expect(S.contains(warnings.messages[0], "main-editor"));
        expect(S.contains(warnings.messages[0], "zero-size"));
    } @test

    a_window_with_no_room_reports_nothing :: () {
        app: Squeezed;
        warnings: Warnings;
        ui := headless(.{ width = 400, height = 300 });

        defer {
            free(*ui);
            free(*app.edit);
            for warnings.messages free(it);
            array_free(warnings.messages);
        }

        captured := context;
        captured.logger = collect_warning;
        captured.logger_data = *warnings;

        push_context captured {
            mount(*ui, *app, squeezed_build);
            resize(*ui, 0, 0); // a minimized window
            frame(*ui);
            frame(*ui);
            expect_equal(warnings.messages.count, 0);

            // Back at a real size, the widget that has no room there is still reported.
            resize(*ui, 400, 300);
            frame(*ui);
            frame(*ui);
        }

        expect_equal(warnings.messages.count, 1);
    } @test
}
