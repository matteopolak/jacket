// Ours: which part of a window with its own title bar drags it, and which parts are buttons.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Title_Probe :: struct {
        ui: UI_State;
        actions: [..] Window_Action;
        clicked: int;
    }

    title_probe: *Title_Probe;

    record_action :: (window: Window_Type, action: Window_Action) {
        array_add(*title_probe.actions, action);
    }

    build_title_row :: (p: *Title_Probe) {
        for column(.{ grow = 1 }) {
            for row(.{ height = 30 }) {
                title_leading_inset();
                button("File", .{ on_click = handler(p, (p: *Title_Probe) {
                    p.clicked += 1;
                }) });
                title_drag_area();
                window_controls();
            }

            label("content");
        }
    }

    title_start :: (p: *Title_Probe, insets: Title_Insets) {
        title_probe = p;
        p.ui = headless(.{ width = 400, height = 200 });
        p.ui.title_insets = insets;
        p.ui.hooks.window_action = record_action;
        mount(*p.ui, p, build_title_row);
        frame(*p.ui);
    }

    empty_space_in_the_top_row_is_the_caption_and_buttons_are_the_content :: () {
        p: Title_Probe;

        title_start(*p, .{ height = 30, left = 70, right = 138 });

        defer {
            free(*p.ui);
            array_free(p.actions);
        }

        ui := *p.ui;
        file := find_role(ui, .BUTTON, 0);

        // The leading inset keeps the first button clear of the traffic lights.
        expect(file.rect.x >= 70);

        expect(window_hit_at(ui, 10, 10) == .CAPTION);
        expect(window_hit_at(ui, file.rect.x + 2, file.rect.y + 2) == .CLIENT);
        expect(window_hit_at(ui, 200, 10) == .CAPTION);
        expect(window_hit_at(ui, 200, 100) == .CLIENT);

        minimize := find_role(ui, .BUTTON, 1);
        maximize := find_role(ui, .BUTTON, 2);
        close := find_role(ui, .BUTTON, 3);

        expect(window_hit_at(ui, minimize.rect.x + 2, minimize.rect.y + 2) == .MINIMIZE);
        expect(window_hit_at(ui, maximize.rect.x + 2, maximize.rect.y + 2) == .MAXIMIZE);
        expect(window_hit_at(ui, close.rect.x + 2, close.rect.y + 2) == .CLOSE);
    } @test

    the_window_buttons_ask_the_window_to_act :: () {
        p: Title_Probe;

        title_start(*p, .{ height = 30, right = 138 });

        defer {
            free(*p.ui);
            array_free(p.actions);
        }

        ui := *p.ui;

        click(ui, find_role(ui, .BUTTON, 1));
        frame(ui);
        click(ui, find_role(ui, .BUTTON, 2));
        frame(ui);
        click(ui, find_role(ui, .BUTTON, 3));
        frame(ui);

        expect_equal(p.actions.count, 3);
        expect(p.actions[0] == .MINIMIZE);
        expect(p.actions[1] == .TOGGLE_MAXIMIZE);
        expect(p.actions[2] == .CLOSE);
    } @test

    a_system_title_bar_draws_no_buttons_and_no_inset :: () {
        p: Title_Probe;

        title_start(*p, .{});

        defer {
            free(*p.ui);
            array_free(p.actions);
        }

        expect(find_role(*p.ui, .BUTTON, 1) == null);
        expect(find_role(*p.ui, .BUTTON, 0).rect.x < 30);
    } @test
}
