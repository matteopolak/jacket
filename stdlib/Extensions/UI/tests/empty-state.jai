// Empty states: a title, rows with an icon, a label and a shortcut, clicks, hover and the keyboard.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Empty_Probe :: struct {
        ran: [..] string;
        focus: bool;
    }

    run_probe :: (probe: *Empty_Probe, name: string) {
        array_add(*probe.ran, name);
    }

    start_empty :: (ui: *UI_State, probe: *Empty_Probe, focus: bool = false) {
        probe.focus = focus;
        mount(ui, probe, (p: *Empty_Probe) {
            actions: [3] Empty_Action = .[
                .{ label = "New File", icon = .FILE, shortcut = "Ctrl+N", on_select = handler(p, (p: *Empty_Probe) {
                    run_probe(p, "new");
                }) },
                .{ label = "Open Folder…", icon = .FOLDER, shortcut = "Ctrl+K", on_select = handler(p, (p: *Empty_Probe) {
                    run_probe(p, "folder");
                }) },
                .{ label = "Open Terminal", icon = .TERMINAL, on_select = handler(p, (p: *Empty_Probe) {
                    run_probe(p, "terminal");
                }) }
            ];

            empty_state("No file open, how about:", actions, .{ icon = .FILE, focus = p.focus });
        });

        frame(ui);
        frame(ui);
    }

    key :: (ui: *UI_State, code: Key_Code) {
        send_key(ui, code);
        frame(ui);
        frame(ui);
    }

    the_state_builds_a_title_and_a_row_for_each_action :: () {
        ui := headless(.{ width = 500, height = 400 });
        probe: Empty_Probe;

        defer free(*ui);
        defer array_free(probe.ran);

        start_empty(*ui, *probe);

        expect(find_label(*ui, "No file open, how about:") != null);

        new_row := find_label(*ui, "New File");
        folder_row := find_label(*ui, "Open Folder…");

        expect(new_row != null);
        expect_equal(new_row.role, Node_Role.LIST_ITEM);
        expect(new_row.focusable);
        expect(find_label(*ui, "Ctrl+N") != null);
        expect(find_label(*ui, "Open Terminal") != null);

        // Rows are stacked, share one width and keep the shortcut at the right edge.
        expect(folder_row.rect.y > new_row.rect.y);
        expect_equal(folder_row.rect.w, new_row.rect.w);
        expect(find_label(*ui, "Ctrl+N").rect.x > find_label(*ui, "New File").children[1].rect.x + 40);

        // The block is left aligned: the title starts where the rows' icons start, not centred over them.
        expect(find_label(*ui, "No file open, how about:").rect.x < new_row.rect.x + new_row.rect.w / 2);
    } @test

    a_click_runs_the_rows_action :: () {
        ui := headless(.{ width = 500, height = 400 });
        probe: Empty_Probe;

        defer free(*ui);
        defer array_free(probe.ran);

        start_empty(*ui, *probe);

        click(*ui, find_label(*ui, "Open Folder…"));
        frame(*ui);

        expect_equal(probe.ran.count, 1);
        expect_equal(probe.ran[0], "folder");
    } @test

    a_row_lights_up_under_the_pointer :: () {
        ui := headless(.{ width = 500, height = 400 });
        probe: Empty_Probe;

        defer free(*ui);
        defer array_free(probe.ran);

        start_empty(*ui, *probe);

        row := find_label(*ui, "New File");

        expect_equal(row.style.background.a, 0.0);

        send_mouse_move(*ui, row.rect.x + 6, row.rect.y + row.rect.h / 2);
        frame(*ui);
        frame(*ui);
        frame(*ui);

        expect(find_label(*ui, "New File").style.background.a > 0);
        expect_equal(find_label(*ui, "Open Folder…").style.background.a, 0.0);
    } @test

    the_arrow_keys_move_between_rows_and_enter_runs_one :: () {
        ui := headless(.{ width = 500, height = 400 });
        probe: Empty_Probe;

        defer free(*ui);
        defer array_free(probe.ran);

        start_empty(*ui, *probe, true);

        expect(ui.focus == find_label(*ui, "New File"));

        key(*ui, .ARROW_DOWN);
        expect(ui.focus == find_label(*ui, "Open Folder…"));

        key(*ui, .END);
        expect(ui.focus == find_label(*ui, "Open Terminal"));

        // It wraps past the last row, and back.
        key(*ui, .ARROW_DOWN);
        expect(ui.focus == find_label(*ui, "New File"));

        key(*ui, .ARROW_UP);
        expect(ui.focus == find_label(*ui, "Open Terminal"));

        key(*ui, .ENTER);
        expect_equal(probe.ran.count, 1);
        expect_equal(probe.ran[0], "terminal");

        key(*ui, .HOME);
        key(*ui, .SPACEBAR);
        expect_equal(probe.ran.count, 2);
        expect_equal(probe.ran[1], "new");
    } @test

    clicking_a_row_gives_it_the_keyboard :: () {
        ui := headless(.{ width = 500, height = 400 });
        probe: Empty_Probe;

        defer free(*ui);
        defer array_free(probe.ran);

        start_empty(*ui, *probe);

        click(*ui, find_label(*ui, "New File"));
        frame(*ui);
        key(*ui, .ARROW_DOWN);

        expect(ui.focus == find_label(*ui, "Open Folder…"));
    } @test

    a_note_is_one_muted_line :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            empty_note("No messages");
        });
        frame(*ui);

        expect(find_label(*ui, "No messages") != null);
        expect(find_role(*ui, .ICON) == null);
    } @test
}
