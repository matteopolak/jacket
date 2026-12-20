// The slider, and the scroll thumb.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Slider_Probe :: struct {
        ui: UI_State;
        value: *Signal(float);
        changes: int;
        step: float;
    }

    slider_start :: (probe: *Slider_Probe, step: float) {
        probe.step = step;
        probe.ui = headless(.{ width = 300, height = 100 });

        mount(*probe.ui, probe, (p: *Slider_Probe) {
            p.value = signal(5.0);

            for column(.{ padding = 10, align = .START }) {
                slider(p.value, .{ min = 0, max = 10, step = p.step, width = 200, on_change = handler(p, (p: *Slider_Probe) {
                    p.changes += 1;
                }) });
            }
        });
        frame(*probe.ui);
    }

    sliders_follow_clicks_and_drags_and_stay_in_range :: () {
        probe: Slider_Probe;

        slider_start(*probe, 0);
        defer free(*probe.ui);
        ui := *probe.ui;

        node := find_role(ui, .SLIDER);
        y := node.rect.y + node.rect.h / 2;

        click_at(ui, node.rect.x + node.rect.w - 1, y);
        frame(ui);
        expect_equal(peek(probe.value), 10.0);

        send_mouse_move(ui, node.rect.x + node.rect.w / 2, y);
        send_mouse_down(ui);
        send_mouse_move(ui, node.rect.x - 50, y);
        frame(ui);
        send_mouse_up(ui);
        frame(ui);
        expect_equal(peek(probe.value), 0.0);
        expect(probe.changes >= 2);
    } @test

    sliders_snap_to_their_step_and_take_the_keyboard :: () {
        probe: Slider_Probe;

        slider_start(*probe, 2);
        defer free(*probe.ui);
        ui := *probe.ui;

        node := find_role(ui, .SLIDER);

        click_at(ui, node.rect.x + node.rect.w / 2 + 4, node.rect.y + 5);
        frame(ui);
        expect_equal(peek(probe.value) - 2 * floor(peek(probe.value) / 2), 0.0);

        send_key(ui, .HOME);
        frame(ui);
        expect_equal(peek(probe.value), 0.0);

        send_key(ui, .ARROW_RIGHT);
        frame(ui);
        expect_equal(peek(probe.value), 2.0);

        send_key(ui, .END);
        frame(ui);
        expect_equal(peek(probe.value), 10.0);
    } @test

    scroll_containers_draw_a_thumb_only_when_content_overflows :: () {
        ui := headless(.{ width = 200, height = 200 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for column(.{}) {
                for scroll(.{ height = 50 }) {
                    for 0..9 label("row");
                }
            }
        });
        frame(*ui);
        send_mouse_move(*ui, 20, 20);
        send_scroll(*ui, 0, 5);
        frame(*ui);

        thumbs := 0;
        for cmd: ui.draw.cmds if cmd.kind == .RECT && cmd.rect.w == 4 thumbs += 1;

        expect_equal(thumbs, 1);

        ui2 := headless(.{ width = 200, height = 200 });

        defer free(*ui2);

        mount(*ui2, *ui2, (u: *UI_State) {
            for column(.{}) {
                for scroll(.{ height = 50 }) {
                    label("row");
                }
            }
        });
        frame(*ui2);
        send_mouse_move(*ui2, 20, 20);
        send_scroll(*ui2, 0, 5);
        frame(*ui2);

        thumbs = 0;
        for cmd: ui2.draw.cmds if cmd.kind == .RECT && cmd.rect.w == 4 thumbs += 1;

        expect_equal(thumbs, 0);
    } @test
}
