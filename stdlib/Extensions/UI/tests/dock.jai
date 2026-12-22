// The dock: tab groups and splits rearranged by dragging, panes in windows of their own, saved layouts.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    LAYOUT :: #string END
{"areas":[{"root":{"axis":"horizontal","ratio":0.25,
 "first":{"tabs":["scene","assets"],"active":0},
 "second":{"axis":"vertical","ratio":0.7,"first":{"tabs":["viewport"]},"second":{"tabs":["console"]}}}}]}
END

    Editor :: struct {
        ui: UI_State;
        dock: *Dock;
        scene_builds: int;
    }

    start_editor :: (editor: *Editor, panels := false) {
        editor.ui = headless(.{ width = 800, height = 600 });
        editor.dock = create_dock(*editor.ui);
        dock_panels(editor.dock, panels);

        dock_pane(editor.dock, "scene", "Scene", editor, (e: *Editor) {
            e.scene_builds += 1;
            label("scene body");
        });
        dock_pane(editor.dock, "assets", "Assets", editor, (e: *Editor) {
            label("assets body");
        });
        dock_pane(editor.dock, "viewport", "Viewport", editor, (e: *Editor) {
            label("viewport body");
        });
        dock_pane(editor.dock, "console", "Console", editor, (e: *Editor) {
            label("console body");
        });

        mount(*editor.ui, editor.dock, (d: *Dock) {
            dock_view(d);
        });

        expect_equal(dock_load(editor.dock, LAYOUT), "");
        frame_all(*editor.ui);
    }

    // The middle of a node's rectangle.
    center :: (node: *Node) -> float, float {
        return node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2;
    }

    // Press at one point of a window and release at another, with a few frames of movement between.
    drag :: (editor: *Editor, ui: *UI_State, from_x: float, from_y: float, to_x: float, to_y: float) {
        send_mouse_move(ui, from_x, from_y);
        send_mouse_down(ui);
        frame_all(*editor.ui);

        for 1..4 {
            t := it / 4.0;
            send_mouse_move(ui, from_x + (to_x - from_x) * t, from_y + (to_y - from_y) * t);
            frame_all(*editor.ui);
        }

        send_mouse_up(ui);
        frame_all(*editor.ui);
    }

    drag_tab :: (editor: *Editor, name: string, to_x: float, to_y: float) {
        tab := find_label(*editor.ui, name);
        x, y := center(tab);

        drag(editor, *editor.ui, x, y, to_x, to_y);
    }

    layout_of :: (editor: *Editor) -> string {
        return dock_save(editor.dock);
    }

    // Whether the saved layout holds a piece of text.
    layout_has :: (editor: *Editor, part: string) -> bool {
        text := layout_of(editor);
        defer free(text);

        return contains_text(text, part);
    }

    shows :: (ui: *UI_State, text: string) -> bool {
        return find_label(ui, text) != null;
    }

    dock_builds_the_layout_it_was_given :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        expect(shows(*editor.ui, "scene body"));
        expect(!shows(*editor.ui, "assets body"));
        expect(shows(*editor.ui, "viewport body"));
        expect(shows(*editor.ui, "console body"));

        scene := find_label(*editor.ui, "Scene");
        viewport := find_label(*editor.ui, "Viewport");
        console := find_label(*editor.ui, "Console");

        // A quarter of the width on the left; the right side is split 70/30.
        expect_near(find_label(*editor.ui, "viewport body").parent.rect.x, 800 * 0.25, 8);
        expect(viewport.rect.y < console.rect.y);
        expect(scene.rect.x < viewport.rect.x);
    } @test

    clicking_a_tab_selects_it :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        x, y := center(find_label(*editor.ui, "Assets"));

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect(dock_selected(editor.dock, "assets"));
        expect(shows(*editor.ui, "assets body"));
        expect(!shows(*editor.ui, "scene body"));
        expect(shows(*editor.ui, "viewport body")); // other groups stay as they were
    } @test

    picking_a_tab_builds_only_its_group :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        before := editor.scene_builds;

        dock_select(editor.dock, "assets");
        dock_select(editor.dock, "scene");
        frame_all(*editor.ui);

        expect_equal(editor.scene_builds, before + 1);

        // Another group's change leaves this one's widgets alone.
        node := find_label(*editor.ui, "scene body");

        dock_select(editor.dock, "viewport");
        frame_all(*editor.ui);
        expect(find_label(*editor.ui, "scene body") == node);
    } @test

    dragging_a_tab_reorders_it :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        assets := find_label(*editor.ui, "Assets");
        _, y := center(assets);

        // Onto the right half of the last tab: it becomes the last.
        drag_tab(*editor, "Scene", assets.rect.x + assets.rect.w - 2, y);

        expect(layout_has(*editor, "\"tabs\":[\"assets\",\"scene\"]"));
        expect(dock_selected(editor.dock, "scene"));
        expect(find_label(*editor.ui, "Assets").rect.x < find_label(*editor.ui, "Scene").rect.x);

        // And back onto the left half of the first.
        assets = find_label(*editor.ui, "Assets");
        drag_tab(*editor, "Scene", assets.rect.x + 2, y);
        expect(layout_has(*editor, "\"tabs\":[\"scene\",\"assets\"]"));
    } @test

    a_short_press_on_a_tab_is_not_a_drag :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        before := layout_of(*editor);

        defer free(before);

        console := find_label(*editor.ui, "Console");
        x, y := center(console);

        drag(*editor, *editor.ui, x, y, x + 2, y + 1);

        expect_equal(window_count(*editor.ui), 1);
        after := layout_of(*editor);

        defer free(after);
        expect_equal(after, before);
    } @test

    dropping_on_the_middle_joins_the_tabs :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        scene := find_label(*editor.ui, "Scene");
        group := find_label(*editor.ui, "scene body").parent; // the group's content area
        x, y := center(group);

        drag_tab(*editor, "Viewport", x, y);

        expect(layout_has(*editor, "\"tabs\":[\"scene\",\"assets\",\"viewport\"]"));
        expect(dock_selected(editor.dock, "viewport"));
        expect(shows(*editor.ui, "viewport body"));
        expect(!shows(*editor.ui, "scene body"));

        // Its old group is gone; the console takes the whole right column.
        expect(find_label(*editor.ui, "Console").rect.y < 40);
        _ = scene;
    } @test

    dropping_on_an_edge_splits_the_group :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        viewport := find_label(*editor.ui, "viewport body").parent;

        // The left edge of the viewport's group: the console goes to its left.
        drag_tab(*editor, "Console", viewport.rect.x + 5, viewport.rect.y + 40);

        console := find_label(*editor.ui, "Console");
        now_viewport := find_label(*editor.ui, "Viewport");

        expect(console.rect.x < now_viewport.rect.x);
        expect_near(console.rect.y, now_viewport.rect.y, 1);
        expect(layout_has(*editor, "\"first\":{\"tabs\":[\"console\"]"));

        // The bottom edge puts it below.
        viewport = find_label(*editor.ui, "viewport body").parent;
        drag_tab(*editor, "Console", viewport.rect.x + viewport.rect.w / 2, viewport.rect.y + viewport.rect.h - 4);

        console = find_label(*editor.ui, "Console");
        now_viewport = find_label(*editor.ui, "Viewport");

        expect(console.rect.y > now_viewport.rect.y);
        expect_near(console.rect.x, now_viewport.rect.x, 1);
    } @test

    // The drop preview: a rounded translucent fill over the accent.
    is_preview :: (cmd: Draw_Cmd) -> bool {
        return cmd.kind == .RECT && cmd.radius > 0 && cmd.color.a > 0 && cmd.color.a < 0.25 && cmd.color.r == default_theme().accent.r;
    }

    the_drop_zone_is_previewed_while_dragging :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        viewport := find_label(*editor.ui, "viewport body");
        x, y := center(find_label(*editor.ui, "Console"));

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        frame_all(*editor.ui);
        send_mouse_move(*editor.ui, viewport.rect.x + 4, viewport.rect.y + 40);
        frame_all(*editor.ui);

        found := false;
        half := false;
        ghost := false;

        for editor.ui.draw.cmds {
            if is_preview(it) {
                found = true;
                half = it.rect.w < viewport.rect.w * 0.6 && it.rect.w > viewport.rect.w * 0.4;
            }

            // The tab's ghost, a card with a shadow, follows the pointer.
            if it.kind == .SHADOW && it.rect.x > viewport.rect.x && it.rect.y > viewport.rect.y + 30 ghost = true;
        }

        expect(found);
        expect(half);
        expect(ghost);
        expect_equal(window_count(*editor.ui), 1);

        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        for editor.ui.draw.cmds expect(!is_preview(it));
    } @test

    dragging_outside_every_window_shows_where_the_pane_would_open :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        x, y := center(find_label(*editor.ui, "Console"));

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        frame_all(*editor.ui);
        send_mouse_move(*editor.ui, 900, 200);
        frame_all(*editor.ui);

        // A small window under the pointer says a release opens the pane there.
        expect_equal(window_count(*editor.ui), 2);
        ghost := window_ids(*editor.ui)[1];

        expect(shows(window_ui(*editor.ui, ghost), "Console"));
        expect(shows(window_ui(*editor.ui, ghost), "Release to open in a new window"));
        expect(contains(window_rect(*editor.ui, ghost), 900, 200));
        expect(dock_window(editor.dock, "console") == MAIN_WINDOW);

        // It follows the pointer.
        send_mouse_move(*editor.ui, 950, 260);
        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 2);
        expect(contains(window_rect(*editor.ui, ghost), 950, 260));

        // Back over the dock it goes away and nothing is detached.
        send_mouse_move(*editor.ui, 400, 300);
        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 1);

        // Out again and released: the pane opens where the ghost was, and the ghost is gone.
        send_mouse_move(*editor.ui, 900, 200);
        frame_all(*editor.ui);
        ghost_rect := window_rect(*editor.ui, window_ids(*editor.ui)[1]);

        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect_equal(window_count(*editor.ui), 2);
        window := dock_window(editor.dock, "console");

        expect(window != MAIN_WINDOW);
        rect := window_rect(*editor.ui, window);

        expect_equal(rect.x, ghost_rect.x);
        expect_equal(rect.y, ghost_rect.y);
        expect(shows(window_ui(*editor.ui, window), "console body"));
    } @test

    split_dividers_light_up_under_the_pointer :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        bar := find_role(*editor.ui, .SEPARATOR);

        expect(bar != null);
        expect(min(bar.rect.w, bar.rect.h) >= 6);

        before := bar.cmds.count;
        x, y := center(bar);

        send_mouse_move(*editor.ui, x, y);
        for 1..30 frame_all(*editor.ui);

        expect(interaction_of(bar).hovered);
        expect(bar.cmds.count > before);
    } @test

    dragging_outside_the_window_opens_a_new_one :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        drag_tab(*editor, "Console", 900, 200);

        expect_equal(window_count(*editor.ui), 2);

        window := dock_window(editor.dock, "console");

        expect(window != MAIN_WINDOW);

        second := window_ui(*editor.ui, window);

        expect(second != null);
        expect(shows(second, "console body"));
        expect(shows(second, "Console"));
        expect(!shows(*editor.ui, "console body"));

        // The window sits where the tab was dropped.
        rect := window_rect(*editor.ui, window);

        expect(rect.x > 800 - 100);

        // The viewport has the right column to itself now.
        expect(find_label(*editor.ui, "viewport body").parent.rect.h > 400);
    } @test

    the_pop_out_button_and_double_click_detach :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        // The second "Pop out" belongs to the viewport's group.
        button := find(*editor.ui, .{ label = "Pop out", index = 1 });

        expect(button != null);

        x, y := center(button);

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect_equal(window_count(*editor.ui), 2);
        expect(dock_window(editor.dock, "viewport") != MAIN_WINDOW);

        x, y = center(find_label(*editor.ui, "Console"));
        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        send_mouse_up(*editor.ui);
        send_mouse_down(*editor.ui);
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect_equal(window_count(*editor.ui), 3);
        expect(dock_window(editor.dock, "console") != MAIN_WINDOW);
    } @test

    dropping_a_detached_tab_on_the_dock_puts_it_back :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        drag_tab(*editor, "Console", 900, 200);

        window := dock_window(editor.dock, "console");
        second := window_ui(*editor.ui, window);
        origin := window_rect(*editor.ui, window);
        tab := find_label(second, "Console");
        x, y := center(tab);

        assets := find_label(*editor.ui, "Assets");

        // The drop point is in the main window, so it is outside the pressed window's own bounds.
        target_x := assets.rect.x + assets.rect.w - 2 - origin.x;
        target_y := assets.rect.y + assets.rect.h / 2 - origin.y;

        drag(*editor, second, x, y, target_x, target_y);

        expect_equal(window_count(*editor.ui), 1);
        expect(dock_window(editor.dock, "console") == MAIN_WINDOW);
        expect(layout_has(*editor, "\"tabs\":[\"scene\",\"assets\",\"console\"]"));
        expect(shows(*editor.ui, "console body"));
    } @test

    closing_a_detached_window_docks_its_panes_back :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        window := dock_detach(editor.dock, "assets", 600, 50);

        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 2);

        dock_redock(editor.dock, window);
        frame_all(*editor.ui);

        expect_equal(window_count(*editor.ui), 1);
        expect(dock_window(editor.dock, "assets") == MAIN_WINDOW);
        expect(find_label(*editor.ui, "Assets") != null);
    } @test

    closing_a_tab_hides_the_pane :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        close := find_label(*editor.ui, "Close");
        x, y := center(close);

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect(!dock_is_open(editor.dock, "scene"));
        expect(shows(*editor.ui, "assets body")); // the next tab is shown
        expect(find_label(*editor.ui, "Scene") == null);

        dock_select(editor.dock, "scene");
        frame_all(*editor.ui);
        expect(dock_is_open(editor.dock, "scene"));
        expect(shows(*editor.ui, "scene body"));
    } @test

    closing_the_last_tab_of_a_window_closes_it :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        dock_detach(editor.dock, "console", 600, 50);
        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 2);

        dock_close_pane(editor.dock, "console");
        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 1);
    } @test

    removing_a_pane_forgets_it_and_a_new_one_takes_its_id :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        dock_remove_pane(editor.dock, "console");
        frame_all(*editor.ui);
        expect(!dock_is_open(editor.dock, "console"));
        expect(!shows(*editor.ui, "console body"));

        // Selecting an id that is gone does nothing.
        dock_select(editor.dock, "console");
        expect(!dock_is_open(editor.dock, "console"));

        // The id can be used again: the new pane goes to the main window.
        dock_pane(editor.dock, "console", "Console", *editor, (e: *Editor) {
            label("second console");
        });
        frame_all(*editor.ui);
        expect(dock_is_open(editor.dock, "console"));

        dock_select(editor.dock, "console");
        frame_all(*editor.ui);
        expect(shows(*editor.ui, "second console"));

        dock_remove_pane(editor.dock, "missing"); // no such pane: nothing happens
    } @test

    dragging_the_divider_resizes_and_is_saved :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        scene := find_label(*editor.ui, "scene body");
        viewport := find_label(*editor.ui, "viewport body");
        edge := scene.rect.x + scene.rect.w + 2; // inside the divider between them
        y := scene.rect.y + 100;

        before := viewport.rect.x;

        drag(*editor, *editor.ui, edge, y, edge + 100, y);

        expect_near(find_label(*editor.ui, "viewport body").rect.x - before, 100, 2);
        expect(layout_has(*editor, "\"flex\":\"second\"")); // the scene pane keeps the size it was dragged to
    } @test

    layout_survives_a_save_and_load :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        dock_move(editor.dock, "console", "viewport", .LEFT);
        dock_detach(editor.dock, "assets", 700, 90);
        frame_all(*editor.ui);

        saved := layout_of(*editor);

        defer free(saved);

        expect(contains_text(saved, "\"x\":700"));

        other: Editor;

        start_editor(*other);
        defer free(*other.ui);

        expect_equal(dock_load(other.dock, saved), "");
        frame_all(*other.ui);

        expect_equal(window_count(*other.ui), 2);
        expect(dock_window(other.dock, "assets") != MAIN_WINDOW);

        again := layout_of(*other);

        defer free(again);

        expect_equal(again, saved);

        pretty := dock_save(other.dock, true);

        defer free(pretty);
        expect(pretty.count > saved.count);
        expect_equal(dock_load(other.dock, pretty), "");
        frame_all(*other.ui);

        final := layout_of(*other);

        defer free(final);
        expect_equal(final, saved);
        expect_equal(window_count(*other.ui), 2);
    } @test

    a_bad_layout_changes_nothing :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        before := layout_of(*editor);

        defer free(before);

        expect(dock_load(editor.dock, "[") != "");
        expect(dock_load(editor.dock, "{}") != "");
        expect(dock_load(editor.dock, "{\"areas\":[{\"root\":{\"tabs\":5}}]}") != "");
        expect(dock_load(editor.dock, "{\"areas\":[{\"root\":{\"axis\":\"diagonal\",\"first\":{},\"second\":{}}}]}") != "");

        after := layout_of(*editor);

        defer free(after);
        expect_equal(after, before);
    } @test

    unknown_panes_are_left_out_of_a_loaded_layout :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        error := dock_load(editor.dock, "{\"areas\":[{\"root\":{\"tabs\":[\"ghost\",\"assets\"]}}]}");

        frame_all(*editor.ui);

        expect_equal(error, "");
        expect(!dock_is_open(editor.dock, "scene")); // not named: closed
        expect(shows(*editor.ui, "assets body"));
    } @test

    panes_keep_their_places_across_a_detach_and_redock :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        window := dock_detach(editor.dock, "scene", 640, 20);

        frame_all(*editor.ui);

        // The window holds one pane; detaching it again changes nothing.
        expect(dock_detach(editor.dock, "scene", 10, 10) == window);
        expect_equal(window_count(*editor.ui), 2);
        expect(dock_is_open(editor.dock, "assets"));
        expect(shows(*editor.ui, "assets body"));
    } @test

    a_pane_without_a_header_shows_its_header_when_another_joins :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        dock_load(editor.dock, LAYOUT);
        dock_hide_header(editor.dock, "viewport");
        frame_all(*editor.ui);

        // Alone in its group, the viewport has no tab; the scene and assets group keeps its tabs.
        expect(find_tab_named(*editor.ui, "Viewport") == null);
        expect(find_tab_named(*editor.ui, "Scene") != null);
        expect(shows(*editor.ui, "viewport body"));

        dock_move(editor.dock, "console", "viewport", .CENTER);
        frame_all(*editor.ui);

        expect(find_tab_named(*editor.ui, "Viewport") != null);
        expect(find_tab_named(*editor.ui, "Console") != null);
    } @test

    find_tab_named :: (ui: *UI_State, name: string) -> *Node {
        for 0..31 {
            node := find_role(ui, .TAB, it);

            if !node return null;
            if node.label == name return node;
        }

        return null;
    }

    moving_a_closed_pane_opens_it_beside_the_target :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        dock_load(editor.dock, LAYOUT);
        dock_close_pane(editor.dock, "console");
        frame_all(*editor.ui);
        expect(!dock_is_open(editor.dock, "console"));

        dock_move(editor.dock, "console", "viewport", .BOTTOM);
        frame_all(*editor.ui);

        expect(dock_is_open(editor.dock, "console"));
        expect(shows(*editor.ui, "console body"));
        expect(find_label(*editor.ui, "console body").rect.y > find_label(*editor.ui, "viewport body").rect.y);
    } @test

    a_panel_has_a_hairline_a_radius_and_a_small_gap :: () {
        editor: Editor;

        start_editor(*editor, true);
        defer free(*editor.ui);

        t := theme_of(*editor.ui);
        body := find_label(*editor.ui, "scene body");

        require(body != null);

        panel := body.parent;

        for 0..8 {
            if !panel || panel.style.border > 0 break;

            panel = panel.parent;
        }

        require(panel != null && panel.style.border > 0);
        expect(panel.style.radius == t.panel_radius);
        expect(panel.style.border_color == t.panel_outline);
        expect(panel.style.border <= 1);

        // One panel's edge to the window's is the gap and no more.
        expect(panel.rect.x >= t.panel_gap && panel.rect.x < t.panel_gap + 2);
        expect_equal(t.panel_gap, 3.0);
    } @test

    a_headed_panel_is_rounded_on_every_side_with_its_tabs_above :: () {
        editor: Editor;

        start_editor(*editor, true);
        defer free(*editor.ui);

        t := theme_of(*editor.ui);
        body := find_label(*editor.ui, "scene body");
        tab := find_label(*editor.ui, "Scene");

        require(body != null && tab != null);

        panel := body.parent;

        for 0..8 {
            if !panel || panel.style.border > 0 break;

            panel = panel.parent;
        }

        require(panel != null && panel.style.border > 0);

        // The tab row is above the panel rect and paints nothing behind the tabs, so the window shows around them.
        expect(tab.rect.y + tab.rect.h <= panel.rect.y, "the tabs sit above the panel");
        expect(tab.parent.rect.y + tab.parent.rect.h <= panel.rect.y + 0.01);
        expect(tab.parent.style.background.a == 0, "the tab row has no surface of its own");

        // The panel is the one rounded rectangle, so all four corners are rounded, and nothing around it is.
        expect(panel.style.radius == t.panel_radius);
        expect(panel.parent.style.radius == 0 && panel.parent.style.border == 0 && panel.parent.style.background.a == 0, "the group itself is not drawn");

        drawn := 0;

        // Drawn rectangles are snapped to whole pixels.
        for editor.ui.draw.cmds {
            if it.kind == .RECT && abs(it.rect.x - panel.rect.x) <= 0.5 && abs(it.rect.y - panel.rect.y) <= 0.5 && abs(it.rect.w - panel.rect.w) <= 0.5 && abs(it.rect.h - panel.rect.h) <= 0.5 {
                drawn += 1;
                expect(it.radius == t.panel_radius);
            }
        }

        expect(drawn > 0, "the panel is drawn at its own rect");
    } @test

    // Press on a tab of the main window and move to a point, keeping the button held.
    hold_tab :: (editor: *Editor, name: string, to_x: float, to_y: float) {
        x, y := center(find_label(*editor.ui, name));

        send_mouse_move(*editor.ui, x, y);
        send_mouse_down(*editor.ui);
        frame_all(*editor.ui);
        send_mouse_move(*editor.ui, to_x, to_y);
        frame_all(*editor.ui);
    }

    release :: (editor: *Editor) {
        send_mouse_move(*editor.ui, 400, 300);
        frame_all(*editor.ui);
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);
    }

    rebuilding_the_dragged_tab_cancels_its_drag :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        hold_tab(*editor, "Assets", 2000, 2000);
        expect_equal(window_count(*editor.ui), 2); // the ghost

        dock_pane(editor.dock, "log", "Log", *editor, (e: *Editor) {
            label("log body");
        });
        frame_all(*editor.ui);
        expect_equal(window_count(*editor.ui), 1);

        release(*editor);
        expect_equal(window_count(*editor.ui), 1);
        expect(layout_has(*editor, "\"tabs\":[\"scene\",\"assets\",\"log\"]"));

        // The next drag works.
        drag_tab(*editor, "Assets", 900, 200);
        expect(dock_window(editor.dock, "assets") != MAIN_WINDOW);
    } @test

    removing_the_dragged_pane_cancels_its_drag :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        hold_tab(*editor, "Assets", 400, 300);
        dock_remove_pane(editor.dock, "assets");
        resize(*editor.ui, 640, 480);
        frame_all(*editor.ui);
        release(*editor);

        expect_equal(window_count(*editor.ui), 1);
        expect(!dock_is_open(editor.dock, "assets"));
        expect(dock_window(editor.dock, "scene") == MAIN_WINDOW);
    } @test

    closing_the_window_under_a_drag_cancels_it :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        window := dock_detach(editor.dock, "assets", 900, 0);

        frame_all(*editor.ui);

        over := window_rect(*editor.ui, window);

        hold_tab(*editor, "Console", over.x + over.w / 2, over.h / 2);
        dock_close_pane(editor.dock, "assets"); // the window under the pointer goes away
        frame_all(*editor.ui);
        dock_select(editor.dock, "scene"); // frees the closed window's layout
        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect_equal(window_count(*editor.ui), 1);
        expect(dock_window(editor.dock, "console") == MAIN_WINDOW);
    } @test

    freeing_the_ui_while_a_tab_is_dragged_releases_everything :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        hold_tab(*editor, "Console", 2000, 2000);
        expect_equal(window_count(*editor.ui), 2);
    } @test

    dragging_between_windows_works_when_zoomed :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        set_zoom(*editor.ui, 2);
        window := dock_detach(editor.dock, "assets", 900, 0);

        frame_all(*editor.ui);

        // The centre of the second window on the screen, in the main window's UI points.
        rect := window_rect(*editor.ui, window);
        x := (rect.x + rect.w * 2 / 2) / 2;
        y := (rect.y + rect.h * 2 / 2) / 2;

        hold_tab(*editor, "Console", x, y);

        // The preview and the tab's ghost are drawn inside the second window.
        found := false;

        for window_ui(*editor.ui, window).draw.cmds {
            if is_preview(it) found = it.rect.x >= 0 && it.rect.x + it.rect.w <= rect.w && it.rect.y + it.rect.h <= rect.h;
        }

        expect(found);

        send_mouse_up(*editor.ui);
        frame_all(*editor.ui);

        expect(dock_window(editor.dock, "console") == window);
        expect_equal(window_count(*editor.ui), 2);
    } @test

    popping_out_when_zoomed_opens_beside_the_button :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);

        set_zoom(*editor.ui, 2);
        frame_all(*editor.ui);

        group := find_label(*editor.ui, "viewport body").parent.parent;
        // The main window's content starts at the screen's corner; a UI point is two of its points.
        corner := Vec2.{ (group.rect.x + 30) * 2, (group.rect.y + 30) * 2 };
        button := find(*editor.ui, .{ label = "Pop out", index = 1 });

        click(*editor.ui, button);
        frame_all(*editor.ui);

        rect := window_rect(*editor.ui, dock_window(editor.dock, "viewport"));

        expect_near(rect.x, corner.x, 1);
        expect_near(rect.y, corner.y, 1);
    } @test

    // A floating window can lose both its panes before anything is shown again.
    closing_both_panes_of_a_floating_window_in_one_handler :: () {
        editor: Editor;

        start_editor(*editor);
        defer free(*editor.ui);
        dock_pane(editor.dock, "tools", "Tools", *editor, (e: *Editor) {
            button("drop", .{ on_click = handler(e, (e: *Editor) {
                dock_close_pane(e.dock, "console");
                dock_close_pane(e.dock, "assets");
            }) });
        });
        dock_select(editor.dock, "tools");
        dock_detach(editor.dock, "console", 900, 40);
        dock_move(editor.dock, "assets", "console", .CENTER);
        frame_all(*editor.ui);

        click(*editor.ui, find_label(*editor.ui, "drop"));
        frame_all(*editor.ui);
        expect(!dock_is_open(editor.dock, "console"));
        expect(!dock_is_open(editor.dock, "assets"));
    } @test

    theme_of :: (ui: *UI_State) -> Theme {
        push_ui(ui);
        defer pop_ui();

        return theme();
    }
}
