// The texture pane: its display command, size callback and input. The tests that draw it on a GPU are
// tests/driven/gpu-view.jai, which needs an adapter and wgpu-native.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/Font";
    #import "Extensions/WebGPU";
    #import "Window_Creation";

    Pane_Probe :: struct {
        view: *Signal(WGPUTextureView);
        width: int;
        height: int;
        resizes: int;
        events: [..] Gpu_View_Event;
    }

    build_pane :: (probe: *Pane_Probe, style: Node_Style) -> *Node {
        return gpu_view(probe.view, .{
            style = style,
            on_resize = gpu_resize_handler(probe, (probe: *Pane_Probe, width: int, height: int) {
                probe.width = width;
                probe.height = height;
                probe.resizes += 1;
            }),
            on_input = gpu_input_handler(probe, (probe: *Pane_Probe, event: Gpu_View_Event) {
                array_add(*probe.events, event);
            }),
        });
    }

    rgba :: (r: u8, g: u8, b: u8) -> [4] u8 {
        return .[r, g, b, 255];
    }

    pixel_at :: (image: Rendered_Image, x: int, y: int) -> [4] u8 {
        at := (y * image.width + x) * 4;
        return .[image.pixels[at], image.pixels[at + 1], image.pixels[at + 2], image.pixels[at + 3]];
    }

    pane_records_one_gpu_view_command :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) 4096);

            for column(.{ padding = 10 }) {
                label("above");
                build_pane(probe, .{ width = 80, height = 40 });
            }
        });
        frame(*ui);

        found := 0;

        for cmd: ui.draw.cmds {
            if cmd.kind != .GPU_VIEW continue;

            found += 1;
            expect(cmd.view == cast(WGPUTextureView) 4096);
            expect_equal(cmd.rect.w, 80.0);
            expect_equal(cmd.rect.h, 40.0);
        }

        expect_equal(found, 1);

        // A new texture replaces the command's view and nothing else is laid out again.
        before := ui.stats.nodes_measured;

        set(probe.view, cast(WGPUTextureView) 8192);
        frame(*ui);

        for cmd: ui.draw.cmds if cmd.kind == .GPU_VIEW expect(cmd.view == cast(WGPUTextureView) 8192);

        expect_equal(ui.stats.nodes_measured, before);
    } @test

    pane_reports_its_size_in_pixels :: () {
        ui := headless(.{ width = 200, height = 100, scale = 2 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for row() {
                build_pane(probe, .{ width = 50, height = 20 });
            }
        });
        frame(*ui);

        expect_equal(probe.resizes, 1);
        expect_equal(probe.width, 100);
        expect_equal(probe.height, 40);

        // The same layout again tells the app nothing.
        resize(*ui, 200, 100);
        frame(*ui);
        expect_equal(probe.resizes, 1);

        // A new window scale changes the pixel size, not the layout.
        set_scale(*ui.text, 3);
        resize(*ui, 200, 100);
        frame(*ui);
        expect_equal(probe.resizes, 2);
        expect_equal(probe.width, 150);
        expect_equal(probe.height, 60);
    } @test

    pane_forwards_pointer_and_keys :: () {
        ui := headless(.{ width = 200, height = 100, scale = 2 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for row() {
                spacer(0);
                build_pane(probe, .{ width = 100, height = 60 });
            }
        });
        frame(*ui);

        pane := find_role(*ui, .CUSTOM);

        expect(pane != null);

        // Hover reports pane-local pixels (points times the scale).
        send_mouse_move(*ui, pane.rect.x + 10, pane.rect.y + 5);
        frame(*ui);
        expect_equal(probe.events.count, 1);
        expect(probe.events[0].kind == .MOVE);
        expect_equal(probe.events[0].x, 20.0);
        expect_equal(probe.events[0].y, 10.0);

        send_mouse_down(*ui);
        send_mouse_down(*ui, .RIGHT);
        send_mouse_move(*ui, pane.rect.x + 30, pane.rect.y + 5);
        frame(*ui);
        expect(probe.events[1].kind == .DOWN && probe.events[1].button == .LEFT);
        expect(probe.events[2].kind == .DOWN && probe.events[2].button == .RIGHT);
        expect(probe.events[3].kind == .MOVE);
        expect_equal(probe.events[3].dx, 40.0);

        // A held button captures the pointer: moves and the release arrive from outside the pane.
        send_mouse_move(*ui, 500, 400);
        send_mouse_up(*ui);
        send_mouse_up(*ui, .RIGHT);
        frame(*ui);
        expect_equal(probe.events.count, 7);
        expect(probe.events[4].kind == .MOVE);
        expect_equal(probe.events[4].x, (500 - pane.rect.x) * 2);
        expect(probe.events[5].kind == .UP && probe.events[5].button == .LEFT);
        expect(probe.events[6].kind == .UP && probe.events[6].button == .RIGHT);

        // Moves outside the pane with nothing held are not the pane's.
        send_mouse_move(*ui, 150, 90);
        frame(*ui);
        expect_equal(probe.events.count, 7);

        send_scroll(*ui, 0, 30);
        send_mouse_move(*ui, pane.rect.x + 1, pane.rect.y + 1);
        send_scroll(*ui, 0, 30);
        frame(*ui);
        wheels := 0;
        for probe.events if it.kind == .WHEEL wheels += 1;

        expect_equal(wheels, 1);

        // Keys and text go to the focused pane (the click focused it).
        count := probe.events.count;

        send_key(*ui, .ARROW_UP);
        send_text(*ui, "w");
        frame(*ui);
        expect_equal(probe.events.count, count + 2);
        expect(probe.events[count].kind == .KEY && probe.events[count].key == .ARROW_UP);
        expect(probe.events[count + 1].kind == .TEXT && probe.events[count + 1].character == #char "w");

        // And so do releases.
        send_key_up(*ui, .ARROW_UP);
        frame(*ui);
        expect_equal(probe.events.count, count + 3);
        expect(probe.events[count + 2].kind == .KEY_UP && probe.events[count + 2].key == .ARROW_UP);
    } @test

    window_key_releases_are_queued :: () {
        ui := headless();

        defer free(*ui);

        native := cast(Window_Type) 77;
        id := open_window(*ui, .{ native = native });
        release := Event.{ type = .KEYBOARD, key_code = .ARROW_UP };

        release.window = native;
        expect(route_event(*ui, release));

        queued := window_ui(*ui, id).input.events;

        expect_equal(queued.count, 1);
        expect(queued[0].kind == .KEY_UP && queued[0].key == .ARROW_UP);
    } @test
}
