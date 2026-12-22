// Several windows that share one UI: routing, layout, scale, shared signals and closing.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Input";
    #import "Window_Creation";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Shared :: struct {
        count: *Signal(int);
        open: *Signal(bool);
        clicks_main: int;
        clicks_tool: int;
        closes: int;
    }

    build_counter :: (shared: *Shared) {
        shared.count = signal(0);

        for column(.{ padding = 10, gap = 4 }) {
            label(shared, (shared: *Shared) -> string {
                return tprint("Count %", get(shared.count));
            });
            button("Main button", .{ on_click = handler(shared, (shared: *Shared) {
                shared.clicks_main += 1;
                set(shared.count, peek(shared.count) + 1);
            }) });
        }
    }

    build_tool :: (shared: *Shared) {
        for column(.{ padding = 10, gap = 4 }) {
            label(shared, (shared: *Shared) -> string {
                return tprint("Tool sees %", get(shared.count));
            });
            button("Tool button", .{ on_click = handler(shared, (shared: *Shared) {
                shared.clicks_tool += 1;
            }) });
        }
    }

    windows_have_their_own_size_and_layout :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, build_counter);
        tool := open_window(*ui, .{ width = 200, height = 120 }, *shared, build_tool);

        frame_all(*ui);

        expect_equal(window_count(*ui), 2);
        expect(tool != MAIN_WINDOW);

        second := window_ui(*ui, tool);

        expect(second != null && second != *ui);
        expect_equal(second.size.x, 200.0);
        expect_equal(second.size.y, 120.0);
        expect_equal(ui.size.x, 400.0);

        // Each window has a root of its own, laid out at its own size.
        expect(second.root != ui.root);
        expect_equal(second.root.rect.w, 200.0);
        expect_equal(ui.root.rect.w, 400.0);
        expect(find_label(*ui, "Tool button") == null);
        expect(find_label(second, "Tool button") != null);
        expect(find_label(second, "Main button") == null);

        // Resizing one window lays out that window only.
        before := ui.stats.nodes_arranged;

        place_window(*ui, tool, .{ 10, 20, 320, 240 });
        frame_all(*ui);
        expect_equal(second.root.rect.w, 320.0);
        expect_equal(ui.root.rect.w, 400.0);
        expect_equal(ui.stats.nodes_arranged, before);
    } @test

    signals_reach_every_window :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, build_counter);
        tool := open_window(*ui, .{ width = 300, height = 200 }, *shared, build_tool);

        frame_all(*ui);

        second := window_ui(*ui, tool);

        expect(find(*ui, .{ text = "Count 0" }) != null);
        expect(find(second, .{ text = "Tool sees 0" }) != null);

        // A click in the first window changes a signal that the second window's label reads.
        click(*ui, find_label(*ui, "Main button"));
        frame_all(*ui);

        expect_equal(shared.clicks_main, 1);
        expect(find(*ui, .{ text = "Count 1" }) != null);
        expect(find(second, .{ text = "Tool sees 1" }) != null);

        // Setting it with the second window's frame running first reaches the first window too.
        set(shared.count, 7);
        frame(second);
        frame_all(*ui);
        expect(find(*ui, .{ text = "Count 7" }) != null);
        expect(find(second, .{ text = "Tool sees 7" }) != null);
    } @test

    conditional_content_builds_in_the_window_it_belongs_to :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, (shared: *Shared) {
            shared.open = signal(false);

            for column() {
                label("first window");
            }
        });
        tool := open_window(*ui, .{ width = 300, height = 200 }, *shared, (shared: *Shared) {
            for column() {
                show(shared, (shared: *Shared) -> bool {
                    return get(shared.open);
                }, (shared: *Shared) {
                    label("details");
                });
            }
        });

        frame_all(*ui);

        second := window_ui(*ui, tool);

        expect(find_label(second, "details") == null);

        // The first window's frame runs the effect that builds the second window's branch.
        set(shared.open, true);
        frame(*ui);
        frame(second);

        expect(find_label(second, "details") != null);
        expect(find_label(*ui, "details") == null);
    } @test

    input_goes_to_the_window_it_came_from :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        shared: Shared;
        first_fake := cast(Window_Type) 1001;
        second_fake := cast(Window_Type) 1002;

        mount(*ui, *shared, build_counter);
        ui.native_window = first_fake;
        tool := open_window(*ui, .{ width = 300, height = 200, native = second_fake }, *shared, build_tool);

        frame_all(*ui);

        second := window_ui(*ui, tool);

        // The events name their window, and nothing else.
        text: Event;
        text.type = .TEXT_INPUT;
        text.window = second_fake;
        text.utf32 = #char "x";

        expect(route_event(*ui, text));
        expect_equal(second.input.events.count, 1);
        expect_equal(ui.input.events.count, 0);

        text.window = first_fake;
        expect(route_event(*ui, text));
        expect_equal(ui.input.events.count, 1);

        text.window = cast(Window_Type) 999;
        expect(!route_event(*ui, text));
        expect_equal(ui.input.events.count, 1);
        expect_equal(second.input.events.count, 1);

        // A click at the same point hits each window's own button.
        point := find_label(second, "Tool button");

        send_mouse_move(second, point.rect.x + 2, point.rect.y + 2);
        send_mouse_down(second);
        send_mouse_up(second);
        frame_all(*ui);

        expect_equal(shared.clicks_tool, 1);
        expect_equal(shared.clicks_main, 0);
    } @test

    closing_the_os_frame_asks_the_app :: () {
        ui := headless();

        defer free(*ui);

        shared: Shared;
        fake := cast(Window_Type) 2001;

        id := open_window(*ui, .{ native = fake, on_close = close_handler(*shared, (shared: *Shared, ui: *UI_State, window: Window_Id) -> bool {
            shared.closes += 1;
            return false; // the app keeps the window
        }) });

        frame_all(*ui);

        quit: Event;
        quit.type = .QUIT;
        quit.window = fake;

        expect(route_event(*ui, quit));
        frame_all(*ui);
        expect_equal(shared.closes, 1);
        expect_equal(window_count(*ui), 2);

        // Without a handler that refuses, the frame closes the window.
        other := open_window(*ui, .{ native = cast(Window_Type) 2002 });

        quit.window = cast(Window_Type) 2002;
        route_event(*ui, quit);
        frame_all(*ui);
        expect_equal(window_count(*ui), 2);
        expect(window_ui(*ui, other) == null);
        expect(window_ui(*ui, id) != null);

        // The first window's frame ends the app.
        quit.window = cast(Window_Type) 0;
        route_event(*ui, quit);
        expect(ui.quit);
    } @test

    the_first_window_asks_before_the_app_ends :: () {
        ui := headless();

        defer free(*ui);

        asked := 0;
        fake := cast(Window_Type) 1001;

        ui.native_window = fake;
        set_close_handler(*ui, MAIN_WINDOW, close_handler(*asked, (n: *int, owner: *UI_State, window: Window_Id) -> bool {
            n.* += 1;
            return n.* > 1;
        }));
        frame_all(*ui);

        quit: Event;
        quit.type = .QUIT;
        quit.window = fake;

        route_event(*ui, quit);
        expect_equal(asked, 1);
        expect(!ui.quit);

        route_event(*ui, quit);
        expect_equal(asked, 2);
        expect(ui.quit);
    } @test

    // Ours: a menu left open would cover the question the handler asks.
    closing_a_window_closes_its_open_menu_first :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        fake := cast(Window_Type) 1001;

        ui.native_window = fake;
        set_close_handler(*ui, MAIN_WINDOW, close_handler(*ui, (u: *UI_State, owner: *UI_State, window: Window_Id) -> bool {
            return false;
        }));
        frame_all(*ui);

        menu := popup(*ui, .{ 10, 10, 40, 10 }, *ui, (u: *UI_State) {
            label("Cut");
        });

        frame_all(*ui);
        expect(is_open(menu));

        quit: Event;
        quit.type = .QUIT;
        quit.window = fake;

        route_event(*ui, quit);
        frame_all(*ui);
        expect(!is_open(menu));
        expect(!ui.quit);
    } @test

    closing_a_window_frees_its_widgets :: () {
        ui := headless();

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, build_counter);
        tool := open_window(*ui, .{}, *shared, build_tool);

        frame_all(*ui);

        second := window_ui(*ui, tool);
        nodes := second.stats.nodes_created;

        expect(nodes > 0);

        // The window's own button closes it: the window must outlive the handler that closes it.
        close(*ui, tool);
        expect(window_ui(*ui, tool) == null);
        expect_equal(window_count(*ui), 1);
        frame_all(*ui);

        expect_equal(window_count(*ui), 1);
        expect_equal(ui.windows.count, 1);

        // Signals still update the first window after the second is gone.
        click(*ui, find_label(*ui, "Main button"));
        frame_all(*ui);
        expect(find(*ui, .{ text = "Count 1" }) != null);

        // A closed id is never reused.
        again := open_window(*ui, .{});

        expect(again != tool);
    } @test

    a_click_can_close_its_own_window :: () {
        ui := headless();

        defer free(*ui);

        Closer :: struct {
            ui: *UI_State;
            window: Window_Id;
        }

        closer := Closer.{ *ui, .{} };

        closer.window = open_window(*ui, .{ width = 200, height = 100 }, *closer, (closer: *Closer) {
            button("Close me", .{ on_click = handler(closer, (closer: *Closer) {
                close(closer.ui, closer.window);
            }) });
        });
        frame_all(*ui);

        second := window_ui(*ui, closer.window);

        click(second, find_label(second, "Close me"));
        frame_all(*ui);

        expect_equal(window_count(*ui), 1);
    } @test

    each_window_keeps_its_own_scale :: () {
        ui := headless(.{ width = 200, height = 100, scale = 1 });

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, build_counter);
        tool := open_window(*ui, .{ width = 200, height = 100, scale = 2 }, *shared, build_tool);

        frame_all(*ui);

        second := window_ui(*ui, tool);

        expect_equal(window_scale(*ui, MAIN_WINDOW), 1.0);
        expect_equal(window_scale(*ui, tool), 2.0);

        // The layout is in points, so it matches; the pixels differ.
        expect_equal(find_label(*ui, "Main button").rect.h, find_label(second, "Tool button").rect.h);

        // Synthetic glyphs are every character 0.6 of the font size wide, at any scale: the points match.
        expect_equal(second.text.scale, 2.0);
        expect_equal(ui.text.scale, 1.0);

        // Moving the second window to a monitor with a different scale redraws it alone.
        frame_all(*ui);
        before := ui.stats.nodes_painted;
        second_before := second.stats.nodes_painted;

        set_window_scale(*ui, tool, 3);
        expect_equal(window_scale(*ui, tool), 3.0);
        expect_equal(window_scale(*ui, MAIN_WINDOW), 1.0);
        expect(frame_all(*ui));
        expect(second.stats.nodes_painted > second_before);
        expect_equal(ui.stats.nodes_painted, before);
    } @test

    screen_positions_find_the_window_under_a_point :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        id := open_window(*ui, .{ width = 200, height = 100, x = 500, y = 50, positioned = true });
        other := window_ui(*ui, id);

        expect_equal(window_at(*ui, 100, 100), MAIN_WINDOW);
        expect_equal(window_at(*ui, 550, 100), id);
        expect_equal(window_at(*ui, 450, 100), Window_Id.{});

        point := screen_point(other, 10, 20);

        expect_equal(point.x, 510.0);
        expect_equal(point.y, 70.0);

        // Overlapping windows: the one opened last is on top.
        top := open_window(*ui, .{ width = 100, height = 100, x = 520, y = 60, positioned = true });

        expect_equal(window_at(*ui, 550, 100), top);
        expect_equal(window_at(*ui, 510, 100), id);
    } @test

    freeing_the_ui_frees_every_window :: () {
        ui := headless();
        shared: Shared;

        mount(*ui, *shared, build_counter);
        open_window(*ui, .{}, *shared, build_tool);
        open_window(*ui, .{}, *shared, build_tool);
        frame_all(*ui);
        expect_equal(window_count(*ui), 3);

        free(*ui);

        expect_equal(ui.windows.count, 0);
    } @test

    changing_the_theme_repaints_every_window :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        shared: Shared;

        mount(*ui, *shared, build_counter);
        tool := open_window(*ui, .{ width = 300, height = 200 }, *shared, build_tool);

        frame_all(*ui);

        second := window_ui(*ui, tool);
        original := default_theme().surface_raised;
        recolored := rgb(255, 0, 128);

        expect(draws_color(*ui, original));
        expect(draws_color(second, original));
        expect(!draws_color(*ui, recolored));

        custom := default_theme();
        custom.surface_raised = recolored;
        set_theme(*ui, custom);
        frame_all(*ui);

        expect(draws_color(*ui, recolored));
        expect(draws_color(second, recolored));
        expect_equal(second.theme_value.surface_raised, recolored);
    } @test

    draws_color :: (ui: *UI_State, color: Color) -> bool {
        for ui.draw.cmds if (it.kind == .RECT || it.kind == .GRADIENT) && it.color == color return true;
        return false;
    }

    the_app_has_focus_while_any_window_does :: () {
        ui := headless();

        defer free(*ui);
        fake := cast(Window_Type) 77;

        open_window(*ui, .{ native = fake });

        focus :: (ui: *UI_State, window: Window_Type, kind: type_of(Event.window_event_type)) {
            event: Event;
            event.type = .WINDOW;
            event.window = window;
            event.window_event_type = kind;
            route_event(ui, event);
        }

        Native :: #import "Window_Type";

        focus(*ui, Native.INVALID_WINDOW, .LOST_FOCUS); // the first, headless window
        expect(app_focused(*ui));

        focus(*ui, fake, .LOST_FOCUS);
        expect(!app_focused(*ui));

        focus(*ui, fake, .GAINED_FOCUS);
        expect(app_focused(*ui));
    } @test

    screen_positions_allow_for_the_zoom :: () {
        ui := headless(.{ width = 800, height = 600 });

        defer free(*ui);

        set_zoom(*ui, 2);
        side := open_window(*ui, .{ width = 100, height = 100, x = 900, y = 10, positioned = true });

        // The first window still covers 800 by 600 system points, the second 200 by 200.
        expect_equal(window_at(*ui, 600, 500), MAIN_WINDOW);
        expect_equal(window_at(*ui, 1050, 150), side);

        point := screen_point(window_ui(*ui, side), 10, 5);

        expect_equal(point.x, 920.0);
        expect_equal(point.y, 20.0);
    } @test

    closing_a_window_frees_the_popups_open_in_it :: () {
        freed := 0;
        ui := headless(.{ width = 800, height = 600 });

        frame(*ui);
        side := open_window(*ui, .{ width = 200, height = 120 });

        frame_all(*ui);
        popup(window_ui(*ui, side), .{ 10, 10, 10, 10 }, *freed, (freed: *int) {
            on_cleanup(freed, (freed: *int) {
                freed.* += 1;
            });
            label("in popup");
        });
        frame_all(*ui);

        close(*ui, side);
        frame_all(*ui);
        expect_equal(freed, 1);

        // A palette open in a window, and one over the first window when the whole UI goes.
        commands: [1] Palette_Command = .[.{ label = "Save" }];

        side = open_window(*ui, .{ width = 400, height = 300 });
        frame_all(*ui);
        command_palette(window_ui(*ui, side), commands);
        command_palette(*ui, commands);
        frame_all(*ui);
        close(*ui, side);
        frame_all(*ui);
        free(*ui);
    } @test
}
