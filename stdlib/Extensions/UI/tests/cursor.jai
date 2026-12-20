// Ours: the mouse cursor each kind of node asks for, and when the platform setter runs.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Cursor_Probe :: struct {
        ui: UI_State;
        calls: int;
        last: Cursor_Kind;
        edit: Text_Edit;
        position: *Signal(float);
    }

    #add_context cursor_probe: *Cursor_Probe;

    record_cursor :: (window: Window_Type, kind: Cursor_Kind) {
        context.cursor_probe.calls += 1;
        context.cursor_probe.last = kind;
    }

    hover_node :: (node: *Node) {
        send_mouse_move(*context.cursor_probe.ui, node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2);
        frame(*context.cursor_probe.ui);
    }

    nodes_ask_for_their_cursor_and_the_setter_runs_on_change :: () {
        state := New(Cursor_Probe);

        defer free(state);

        context.cursor_probe = state;
        state.ui = headless(.{ width = 400, height = 300 });

        defer {
            free(*state.ui);
            free(*state.edit);
        }

        state.ui.hooks.set_cursor = record_cursor;

        mount(*state.ui, state, (p: *Cursor_Probe) {
            for column(.{ padding = 10, gap = 10, align = .START }) {
                button("Go", .{ on_click = handler(p, (p: *Cursor_Probe) {}) });
                button("Off", .{ enabled = false });
                label("plain");
            }
        });
        frame(*state.ui);

        go := find_role(*state.ui, .BUTTON, 0);
        off := find_role(*state.ui, .BUTTON, 1);

        expect(go != null);
        expect(off != null);
        expect_equal(cast(int) state.ui.input.cursor, cast(int) Cursor_Kind.ARROW);

        hover_node(go);
        expect_equal(cast(int) state.ui.input.cursor, cast(int) Cursor_Kind.HAND);
        expect_equal(state.calls, 1);
        expect_equal(cast(int) state.last, cast(int) Cursor_Kind.HAND);

        // Moving within the same shape does not call the setter again.
        send_mouse_move(*state.ui, go.rect.x + 2, go.rect.y + 2);
        frame(*state.ui);
        expect_equal(state.calls, 1);

        hover_node(off);
        expect_equal(cast(int) state.ui.input.cursor, cast(int) Cursor_Kind.ARROW);
        expect_equal(state.calls, 2);
        expect_equal(cast(int) state.last, cast(int) Cursor_Kind.ARROW);
    } @test

    text_fields_and_split_bars_ask_for_their_cursor :: () {
        state := New(Cursor_Probe);

        defer free(state);

        context.cursor_probe = state;
        state.ui = headless(.{ width = 400, height = 300 });

        defer {
            free(*state.ui);
            free(*state.edit);
        }

        state.ui.hooks.set_cursor = record_cursor;

        mount(*state.ui, state, (p: *Cursor_Probe) {
            p.position = signal(200.0);

            for pane: split(.HORIZONTAL, p.position) {
                if pane == 0 text_field(*p.edit);
                else label("right");
            }
        });
        frame(*state.ui);

        field := find_role(*state.ui, .TEXT_FIELD);
        bar := find_role(*state.ui, .SEPARATOR);

        expect(field != null);
        expect(bar != null);

        hover_node(field);
        expect_equal(cast(int) state.ui.input.cursor, cast(int) Cursor_Kind.TEXT);
        expect_equal(cast(int) state.last, cast(int) Cursor_Kind.TEXT);

        hover_node(bar);
        expect_equal(cast(int) state.ui.input.cursor, cast(int) Cursor_Kind.RESIZE_HORIZONTAL);
        expect_equal(cast(int) state.last, cast(int) Cursor_Kind.RESIZE_HORIZONTAL);
    } @test

    regaining_focus_applies_the_shape_again :: () {
        state := New(Cursor_Probe);

        defer free(state);

        context.cursor_probe = state;
        state.ui = headless(.{ width = 400, height = 300 });

        defer {
            free(*state.ui);
            free(*state.edit);
        }

        state.ui.hooks.set_cursor = record_cursor;

        mount(*state.ui, state, (p: *Cursor_Probe) {
            text_field(*p.edit);
        });
        frame(*state.ui);

        field := find_role(*state.ui, .TEXT_FIELD);

        expect(field != null);
        hover_node(field);
        expect_equal(state.calls, 1);

        // The system resets the pointer when the app is deactivated; coming back must set the shape again.
        event: Event;
        event.type = .WINDOW;
        event.window_event_type = .LOST_FOCUS;
        route_event(*state.ui, event);
        event.window_event_type = .GAINED_FOCUS;
        route_event(*state.ui, event);
        expect_equal(state.calls, 2);
        expect_equal(cast(int) state.last, cast(int) Cursor_Kind.TEXT);
    } @test

}
