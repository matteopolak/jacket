// Tooltips appear after the pointer rests on a node for the delay, counted on the UI's clock.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "String";
    #import "Extensions/UI";

    Passing :: struct {
        shown: *Signal(bool);
    }

    tip_start :: (ui: *UI_State) {
        ui.* = headless(.{ width = 300, height = 200 });

        mount(ui, ui, (u: *UI_State) {
            for row(.{ gap = 20, padding = 10 }) {
                tooltip(button("Play"), "Start the game");
                button("Plain");
            }
        });
        frame(ui);
    }

    hover_node :: (ui: *UI_State, node: *Node) {
        send_mouse_move(ui, node.rect.x + 2, node.rect.y + 2);
        frame(ui);
    }

    tooltips_wait_for_the_delay :: () {
        ui: UI_State;

        tip_start(*ui);
        defer free(*ui);

        hover_node(*ui, find_label(*ui, "Play"));
        expect(find_label(*ui, "Start the game") == null);

        ui.now += TOOLTIP_DELAY_SECONDS / 2;
        frame(*ui);
        expect(find_label(*ui, "Start the game") == null);

        ui.now += TOOLTIP_DELAY_SECONDS;
        frame(*ui);
        frame(*ui);

        tip := find_label(*ui, "Start the game");

        expect(tip != null);
        expect(tip.rect.y > find_label(*ui, "Play").rect.y);
    } @test

    a_tooltip_goes_with_the_widget_it_names :: () {
        app: Passing;
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);
        mount(*ui, *app, (app: *Passing) {
            app.shown = signal(true);

            for column() show(app, (app: *Passing) -> bool {
                return get(app.shown);
            }, (app: *Passing) {
                tooltip(button("Play"), "Start the game");
            });
        });
        frame(*ui);
        hover_node(*ui, find_label(*ui, "Play"));
        ui.now += TOOLTIP_DELAY_SECONDS * 2;
        frame(*ui);
        frame(*ui);
        require(find_label(*ui, "Start the game") != null);

        set(app.shown, false);
        frame(*ui);
        send_mouse_move(*ui, 250, 150);
        frame(*ui);
        frame(*ui);
        expect(find_label(*ui, "Start the game") == null);
    } @test

    the_platform_loop_is_woken_when_a_tooltip_is_due :: () {
        ui: UI_State;

        tip_start(*ui);
        defer free(*ui);

        hover_node(*ui, find_label(*ui, "Play"));
        expect(!needs_frame(*ui));
        expect(next_wake(*ui) > 0);

        ui.now = next_wake(*ui);
        expect(needs_frame(*ui));
    } @test

    moving_away_or_pressing_hides_it :: () {
        ui: UI_State;

        tip_start(*ui);
        defer free(*ui);

        play := find_label(*ui, "Play");

        hover_node(*ui, play);
        ui.now += 1;
        frame(*ui);
        expect(find_label(*ui, "Start the game") != null);

        hover_node(*ui, find_label(*ui, "Plain"));
        frame(*ui);
        expect(find_label(*ui, "Start the game") == null);

        hover_node(*ui, play);
        ui.now += 1;
        frame(*ui);
        expect(find_label(*ui, "Start the game") != null);

        send_mouse_down(*ui);
        frame(*ui);
        expect(find_label(*ui, "Start the game") == null);

        // It does not come back until the pointer moves onto a node again.
        ui.now += 2;
        frame(*ui);
        expect(find_label(*ui, "Start the game") == null);
        expect_equal(next_wake(*ui), 0.0);
    } @test

    nodes_without_a_tooltip_show_none :: () {
        ui: UI_State;

        tip_start(*ui);
        defer free(*ui);

        hover_node(*ui, find_label(*ui, "Plain"));
        ui.now += 5;
        frame(*ui);
        expect_equal(ui.overlays.count, 0);
        expect_equal(next_wake(*ui), 0.0);
    } @test

    tooltips_do_not_block_the_pointer :: () {
        ui: UI_State;

        tip_start(*ui);
        defer free(*ui);

        hover_node(*ui, find_label(*ui, "Play"));
        ui.now += 1;
        frame(*ui);
        frame(*ui);
        expect(find_label(*ui, "Start the game") != null);
        expect(hit_pointer(*ui) == find_label(*ui, "Play"));
    } @test

    show_tip :: (ui: *UI_State, text: string) {
        ui.* = headless(.{ width = 400, height = 300 });

        mount(ui, *text, (text: *string) {
            tooltip(button("Target"), text.*);
        });
        frame(ui);

        target := find_label(ui, "Target");

        hover_node(ui, target);
        ui.now += 1;
        frame(ui);
        frame(ui);
    }

    newlines_stack_a_tooltip_in_rows :: () {
        ui: UI_State;

        show_tip(*ui, "Ambient\nRange: 0 to 4");
        defer free(*ui);

        first := find_label(*ui, "Ambient");
        second := find_label(*ui, "Range: 0 to 4");

        expect(first != null);
        expect(second != null);
        expect(second.rect.y >= first.rect.y + first.rect.h);
        expect_equal(second.rect.x, first.rect.x);
    } @test

    long_lines_wrap_at_the_tooltip_width :: () {
        ui: UI_State;

        text := "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen";

        show_tip(*ui, text);
        defer free(*ui);

        first := find_role(*ui, .TEXT, 0);
        second := find_role(*ui, .TEXT, 1);

        expect(first != null);
        expect(second != null);
        expect(second.rect.y > first.rect.y);
        expect(first.rect.w <= TOOLTIP_MAX_WIDTH + 0.5);
        expect(second.rect.w <= TOOLTIP_MAX_WIDTH + 0.5);
        expect(first.text.count < text.count);
        expect(begins_with(text, first.text));
    } @test

    hit_pointer :: (ui: *UI_State) -> *Node {
        return ui.hover;
    }
}
