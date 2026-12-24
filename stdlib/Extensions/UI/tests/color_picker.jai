// The colour picker: the colour maths, dragging the square and bars, typing hex and channels, and
// following the app's own changes.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Picker_Probe :: struct {
        ui: UI_State;
        color: *Signal(Color);
        changes: int;
    }

    picker_probe_start :: (probe: *Picker_Probe, alpha := true) {
        probe.ui = headless(.{ width = 400, height = 400 });
        probe.color = null;

        mount(*probe.ui, probe, (p: *Picker_Probe) {
            p.color = signal(rgb(255, 0, 0, 128));
            color_picker(p.color, .{ alpha = true, on_change = handler(p, (p: *Picker_Probe) {
                p.changes += 1;
            }) });
        });
        frame(*probe.ui);
        frame(*probe.ui);
    }

    // Presses at a fraction of a node and releases.
    picker_press :: (ui: *UI_State, node: *Node, fx: float, fy: float) {
        send_mouse_move(ui, node.rect.x + node.rect.w * fx, node.rect.y + node.rect.h * fy);
        frame(ui);
        send_mouse_down(ui);
        frame(ui);
        send_mouse_up(ui);
        frame(ui);
    }

    // Empties the focused field: to its end, then enough backspaces.
    picker_clear :: (ui: *UI_State) {
        send_key(ui, .END);
        for 0..11 send_key(ui, .BACKSPACE);
    }

    hsv_round_trips_colours :: () {
        for c: Color.[.{ 1, 0, 0, 1 }, .{ 0.2, 0.5, 0.9, 1 }, .{ 0.9, 0.9, 0.1, 1 }] {
            h, s, v := color_to_hsv(c);
            back := hsv_to_color(h, s, v);
            expect(abs(back.r - c.r) < 0.001 && abs(back.g - c.g) < 0.001 && abs(back.b - c.b) < 0.001);
        }

        // Saturation and value are measured on the encoded values, as a picker shows them.
        _, s, v := color_to_hsv(rgb(128, 128, 128));

        expect(s == 0 && abs(v - 128 / 255.0) < 0.0001);
    } @test

    enter_replaces_text_that_is_no_colour :: () {
        probe: Picker_Probe;

        picker_probe_start(*probe);
        defer free(*probe.ui);

        for index: int.[0, 2] { // the hex field and the green one
            field := find_role(*probe.ui, .TEXT_FIELD, index);
            was := copy_temporary_string(field.value);

            picker_press(*probe.ui, field, 0.5, 0.5);
            picker_clear(*probe.ui);
            send_text(*probe.ui, "zz");
            send_key(*probe.ui, .ENTER);
            frame(*probe.ui);
            expect_equal(find_role(*probe.ui, .TEXT_FIELD, index).value, was);
        }

        expect_equal(probe.changes, 0);
    } @test

    hex_text_parses_with_and_without_alpha :: () {
        c, ok := parse_hex_color("#336699");

        expect(ok && c == rgb(0x33, 0x66, 0x99));

        c, ok = parse_hex_color("ff000080");
        expect(ok && c.r == 1 && abs(c.a - 128 / 255.0) < 0.001);

        _, ok = parse_hex_color("#12345");
        expect(!ok);
        _, ok = parse_hex_color("#GG0000");
        expect(!ok);
    } @test

    dragging_the_square_sets_saturation_and_value :: () {
        probe: Picker_Probe;

        picker_probe_start(*probe);
        defer free(*probe.ui);

        square := find_label(*probe.ui, "Saturation and value");

        expect(square != null);

        // The top right corner is the full hue.
        picker_press(*probe.ui, square, 0.999, 0.001);
        c := peek(probe.color);

        expect(c.r > 0.98 && c.g < 0.02 && c.b < 0.02);
        expect(probe.changes > 0);

        // The bottom edge is black.
        picker_press(*probe.ui, square, 0.5, 0.999);
        c = peek(probe.color);
        expect(c.r < 0.02 && c.g < 0.02 && c.b < 0.02);

        // Alpha was not touched.
        expect(abs(c.a - 128 / 255.0) < 0.01);
    } @test

    the_hue_and_alpha_bars_edit_their_channel :: () {
        probe: Picker_Probe;

        picker_probe_start(*probe);
        defer free(*probe.ui);

        picker_press(*probe.ui, find_label(*probe.ui, "Hue"), 0.5, 0.5);
        c := peek(probe.color);

        expect(c.r < 0.1 && c.g > 0.9 && c.b > 0.9);

        picker_press(*probe.ui, find_label(*probe.ui, "Alpha"), 0.999, 0.5);
        expect(peek(probe.color).a > 0.99);
    } @test

    typing_hex_and_channels_edits_the_colour :: () {
        probe: Picker_Probe;

        picker_probe_start(*probe);
        defer free(*probe.ui);

        hex_field := find_role(*probe.ui, .TEXT_FIELD, 0);

        expect(hex_field != null);
        click(*probe.ui, hex_field);
        frame(*probe.ui);
        picker_clear(*probe.ui);
        send_text(*probe.ui, "#00FF00");
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);

        c := peek(probe.color);

        expect(c.r == 0 && c.g == 1 && c.b == 0);
        expect(abs(c.a - 128 / 255.0) < 0.01); // a six-digit hex keeps the alpha

        blue := find_role(*probe.ui, .TEXT_FIELD, 3);

        click(*probe.ui, blue);
        frame(*probe.ui);
        picker_clear(*probe.ui);
        send_text(*probe.ui, "255");
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);
        expect(peek(probe.color).b == 1);
    } @test

    the_picker_follows_the_app :: () {
        probe: Picker_Probe;

        picker_probe_start(*probe);
        defer free(*probe.ui);

        set(probe.color, rgb(0, 0, 255));
        frame(*probe.ui);
        frame(*probe.ui);

        hex_field := find_role(*probe.ui, .TEXT_FIELD, 0);

        expect_equal(hex_field.value, "#0000FF");
    } @test
}
