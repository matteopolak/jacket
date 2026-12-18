// Drag and drop between nodes: starting, ghost and highlight, dropping, cancelling, and clicks.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Drag_Probe :: struct {
        ui: UI_State;
        clicks: int;
        drops: [..] string;
        drop_info: Drop_Info;
        hovers: int;
        last_id: s64;
    }

    drag_start :: (probe: *Drag_Probe) {
        probe.ui = headless(.{ width = 400, height = 300 });

        mount(*probe.ui, probe, (p: *Drag_Probe) {
            for column(.{ gap = 10, padding = 10, align = .START }) {
                drag_source(list_item("Cube", .{ on_click = handler(p, (p: *Drag_Probe) {
                    p.clicks += 1;
                }) }), "entity", "Cube entity", id = 4);
                drag_source(list_item("wall.png"), "asset", "wall.png", id = 9);

                folder := list_item("Folder");

                drop_target(folder, "entity", drop_handler(p, (p: *Drag_Probe, payload: *Drag_Payload, info: Drop_Info) {
                    array_add(*p.drops, copy_string(payload.label)); // the payload is freed when the handler returns
                    p.drop_info = info;
                    p.last_id = payload.id;
                }), drop_handler(p, (p: *Drag_Probe, payload: *Drag_Payload, info: Drop_Info) {
                    p.hovers += 1;
                }));

                picky := list_item("Picky");

                drop_target(picky, "entity", drop_handler(p, (p: *Drag_Probe, payload: *Drag_Payload, info: Drop_Info) {
                    array_add(*p.drops, sprint("picky:%", payload.id));
                }), can_drop = drop_check(p, (p: *Drag_Probe, payload: *Drag_Payload) -> bool {
                    return payload.id > 5;
                }));

                anything := list_item("Anywhere");

                drop_target(anything, "", drop_handler(p, (p: *Drag_Probe, payload: *Drag_Payload, info: Drop_Info) {
                    array_add(*p.drops, sprint("any:%", payload.kind));
                }));
            }
        });
        frame(*probe.ui);
    }

    drag_free :: (probe: *Drag_Probe) {
        for probe.drops free(it);
        array_free(probe.drops);
        free(*probe.ui);
    }

    press_on :: (ui: *UI_State, label: string) {
        node := find_label(ui, label);
        send_mouse_move(ui, node.rect.x + 4, node.rect.y + node.rect.h / 2);
        send_mouse_down(ui);
        frame(ui);
    }

    move_to :: (ui: *UI_State, label: string, fy: float = 0.5) {
        node := find_label(ui, label);
        send_mouse_move(ui, node.rect.x + 6, node.rect.y + node.rect.h * fy);
        frame(ui);
        frame(ui);
    }

    dropping_on_a_matching_target_runs_on_drop :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        expect(dragging(ui) == null);

        move_to(ui, "Folder");
        payload := dragging(ui);

        expect(payload != null);
        expect_equal(payload.kind, "entity");
        expect_equal(payload.id, 4);
        expect(drop_target_under_pointer(ui) == find_label(ui, "Folder"));

        send_mouse_up(ui);
        frame(ui);

        expect_equal(probe.drops.count, 1);
        expect_equal(probe.drops[0], "Cube entity");
        expect_equal(probe.last_id, 4);
        expect(probe.drop_info.target == find_label(ui, "Folder"));
        expect(dragging(ui) == null);
        expect_equal(probe.clicks, 0);
        expect_equal(ui.overlays.count, 0);
    } @test

    hover_handlers_see_every_move_over_a_target :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        move_to(ui, "Folder", 0.2);
        before := probe.hovers;

        move_to(ui, "Folder", 0.8);
        expect(probe.hovers > before);

        send_mouse_up(ui);
        frame(ui);
        expect(probe.drop_info.fy > 0.6);
        expect(probe.drop_info.fx > 0);
    } @test

    a_target_of_another_kind_does_not_take_the_drop :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "wall.png");
        move_to(ui, "Folder");
        expect(dragging(ui) != null);
        expect(drop_target_under_pointer(ui) == null);

        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.drops.count, 0);
        expect(dragging(ui) == null);
    } @test

    a_target_with_no_kind_takes_anything :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "wall.png");
        move_to(ui, "Anywhere");
        send_mouse_up(ui);
        frame(ui);

        expect_equal(probe.drops.count, 1);
        expect_equal(probe.drops[0], "any:asset");
    } @test

    releasing_over_nothing_cancels :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        send_mouse_move(ui, 300, 250);
        frame(ui);
        expect(dragging(ui) != null);

        send_mouse_up(ui);
        frame(ui);
        expect(dragging(ui) == null);
        expect_equal(probe.drops.count, 0);
        expect_equal(probe.clicks, 0);
    } @test

    escape_cancels_a_drag :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        move_to(ui, "Folder");
        expect(dragging(ui) != null);

        send_key(ui, .ESCAPE);
        frame(ui);
        frame(ui);
        expect(dragging(ui) == null);
        expect_equal(ui.overlays.count, 0);

        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.drops.count, 0);
    } @test

    a_short_press_is_still_a_click :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        click(ui, find_label(ui, "Cube"));
        frame(ui);
        expect_equal(probe.clicks, 1);
        expect(dragging(ui) == null);

        // A wobble under the threshold does not start a drag either.
        node := find_label(ui, "Cube");

        send_mouse_move(ui, node.rect.x + 4, node.rect.y + 4);
        send_mouse_down(ui);
        send_mouse_move(ui, node.rect.x + 6, node.rect.y + 5);
        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.clicks, 2);
    } @test

    the_ghost_and_highlight_are_drawn_above_everything :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        move_to(ui, "Folder");

        ghost := ui.drag.ghost_node;

        expect(ghost != null);
        expect(ghost.cmd_start > find_label(ui, "Folder").cmd_start);

        highlight := false;
        boxes := 0;

        for cmd: ghost.cmds {
            if cmd.kind == .RECT && cmd.border > 0 highlight = true;
            if cmd.kind == .RECT boxes += 1;
        }

        expect(highlight);
        expect_equal(boxes, 2);

        // The highlight goes when the pointer leaves the target.
        before := ghost.cmds.count;

        send_mouse_move(ui, 300, 250);
        frame(ui);
        frame(ui);
        expect(ghost.cmds.count < before);
    } @test

    hovering_still_works_during_a_drag :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        move_to(ui, "Folder");
        expect(ui.hover == find_label(ui, "Folder"));
    } @test

    a_ui_freed_during_a_drag_is_clean :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        press_on(*probe.ui, "Cube");
        move_to(*probe.ui, "Folder");
        drag_free(*probe);
    } @test

    // The border colour of the highlight the ghost draws over the target.
    drag_outline :: (ui: *UI_State) -> Color {
        for cmd: ui.drag.ghost_node.cmds {
            if cmd.kind == .RECT && cmd.border > 0 return cmd.border_color;
        }

        return .{};
    }

    a_target_of_another_kind_is_shown_as_refused :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "wall.png");
        expect(drop_refused_under_pointer(ui) == null);

        move_to(ui, "Folder");
        expect(drop_refused_under_pointer(ui) == find_label(ui, "Folder"));
        expect(drop_target_under_pointer(ui) == null);

        // Over a target that takes it, nothing is refused.
        move_to(ui, "Anywhere");
        expect(drop_refused_under_pointer(ui) == null);
        expect(drop_target_under_pointer(ui) == find_label(ui, "Anywhere"));

        move_to(ui, "Folder");
        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.drops.count, 0);
        expect(drop_refused_under_pointer(ui) == null);
    } @test

    a_can_drop_check_refuses_a_payload_of_the_right_kind :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        // The Cube is entity 4: the check wants more than 5.
        press_on(ui, "Cube");
        move_to(ui, "Picky");
        expect(drop_target_under_pointer(ui) == null);
        expect(drop_refused_under_pointer(ui) == find_label(ui, "Picky"));

        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.drops.count, 0);
    } @test

    a_can_drop_check_that_says_yes_takes_the_drop :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "Cube");
        update_drag_source(find_label(ui, "Cube"), "Cube entity", 9); // a drag starting now carries 9
        cancel_drag(ui);
        press_on(ui, "Cube");
        move_to(ui, "Picky");
        expect(drop_target_under_pointer(ui) == find_label(ui, "Picky"));
        expect(drop_refused_under_pointer(ui) == null);

        send_mouse_up(ui);
        frame(ui);
        expect_equal(probe.drops.count, 1);
        expect_equal(probe.drops[0], "picky:9");
    } @test

    the_ghost_of_a_refused_drop_uses_the_error_colour :: () {
        probe: Drag_Probe;

        drag_start(*probe);
        defer drag_free(*probe);
        ui := *probe.ui;

        press_on(ui, "wall.png");
        move_to(ui, "Anywhere");

        accepted := drag_outline(ui);

        move_to(ui, "Folder");
        refused := drag_outline(ui);

        expect(accepted == default_theme().accent);
        expect(refused == default_theme().error);
    } @test
}
