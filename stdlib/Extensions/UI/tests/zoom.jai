// Ours: zoom scales layout, text and hit-testing together without touching the display's scale.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Zoom_Counter :: struct {
        clicks: int;
    }

    build_zoom_counter :: (counter: *Zoom_Counter) {
        for column(.{ padding = 10, gap = 4, align = .START }) {
            for column(.{ width = 100, height = 40 }) {
                label("Sized");
            }

            button("Zoomed", .{ on_click = handler(counter, (counter: *Zoom_Counter) {
                counter.clicks += 1;
            }) });
        }
    }

    // The node's size in device pixels.
    zoomed_pixel_width :: (ui: *UI_State, text: string) -> float {
        node := find_label(ui, text);

        return node.rect.w * ui.text.scale;
    }

    zoomed_pixel_height :: (ui: *UI_State, text: string) -> float {
        node := find_label(ui, text);

        return node.rect.h * ui.text.scale;
    }

    zoom_scales_what_is_drawn_and_leaves_the_display_scale :: () {
        ui := headless(.{ width = 400, height = 300, scale = 2 });

        defer free(*ui);

        counter: Zoom_Counter;

        mount(*ui, *counter, build_zoom_counter);
        frame(*ui);

        normal := zoomed_pixel_width(*ui, "Zoomed");
        normal_height := zoomed_pixel_height(*ui, "Zoomed");
        box := find_label(*ui, "Sized").parent;

        expect_near(box.rect.w * ui.text.scale, 200.0, 0.01);

        set_zoom(*ui, 1.5);
        frame(*ui);

        expect_equal(ui_zoom(*ui), 1.5);
        expect_equal(window_scale(*ui, MAIN_WINDOW), 2.0);
        expect_equal(ui.text.scale, 3.0);
        expect_near(ui.size.x, 400.0 / 1.5, 0.001);
        expect_near(ui.size.y, 300.0 / 1.5, 0.001);
        expect_near(ui.size.x * ui.text.scale, 800.0, 0.01);

        // A box of fixed points and a button sized by its text are both half as big again in pixels.
        box = find_label(*ui, "Sized").parent;
        expect_near(box.rect.w * ui.text.scale, 300.0, 0.01);
        expect_near(box.rect.h * ui.text.scale, 120.0, 0.01);
        expect_near(zoomed_pixel_width(*ui, "Zoomed") / normal, 1.5, 0.08);
        expect_near(zoomed_pixel_height(*ui, "Zoomed") / normal_height, 1.5, 0.08);
    } @test

    zoom_is_clamped_and_reset_by_setting_one :: () {
        ui := headless(.{ width = 100, height = 100 });

        defer free(*ui);

        set_zoom(*ui, 100);
        expect_equal(ui_zoom(*ui), MAX_ZOOM);
        set_zoom(*ui, 0);
        expect_equal(ui_zoom(*ui), MIN_ZOOM);
        set_zoom(*ui, 1);
        expect_equal(ui.size.x, 100.0);
    } @test

    hit_testing_follows_the_zoomed_layout :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        counter: Zoom_Counter;

        mount(*ui, *counter, build_zoom_counter);
        set_zoom(*ui, 2);
        frame(*ui);

        node := find_label(*ui, "Zoomed");

        // The pointer is sent in the zoomed UI's points, as the window loop converts system points.
        click_at(*ui, node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2);
        frame(*ui);
        expect_equal(counter.clicks, 1);

        // Where the button was before the zoom is empty now.
        click_at(*ui, 2, 2);
        frame(*ui);
        expect_equal(counter.clicks, 1);
    } @test

    windows_opened_later_share_the_zoom :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        set_zoom(*ui, 2);

        tool := open_window(*ui, .{ width = 200, height = 100 });
        second := window_ui(*ui, tool);

        expect_equal(ui_zoom(second), 2.0);
        expect_equal(second.text.scale, 2.0);

        set_zoom(*ui, 1);
        expect_equal(second.text.scale, 1.0);
        expect_equal(second.size.x, 400.0);
    } @test

    zoom_steps_go_to_the_next_step_in_either_direction :: () {
        expect_equal(stepped_zoom(1.0, true), 1.1);
        expect_equal(stepped_zoom(1.0, false), 0.9);
        expect_equal(stepped_zoom(1.05, true), 1.1);
        expect_equal(stepped_zoom(1.05, false), 1.0);
        expect_equal(stepped_zoom(2.0, true), 2.0);
        expect_equal(stepped_zoom(0.8, false), 0.8);
        expect_equal(stepped_zoom(5, false), 2.0);
        expect_equal(stepped_zoom(0.1, true), 0.8);
    } @test

    zoom_keys_need_the_primary_key_and_no_alt :: () {
        primary := Modifiers.{ ctrl = true, super = true };
        with_alt := Modifiers.{ ctrl = true, super = true, alt = true };
        plain := Modifiers.{};

        zoom, was := zoom_after_key(1.0, cast(Key_Code) #char "=", primary);

        expect(was);
        expect_equal(zoom, 1.1);

        zoom, was = zoom_after_key(1.0, cast(Key_Code) #char "+", primary);
        expect(was);
        expect_equal(zoom, 1.1);

        zoom, was = zoom_after_key(1.1, cast(Key_Code) #char "-", primary);
        expect(was);
        expect_equal(zoom, 1.0);

        zoom, was = zoom_after_key(1.5, cast(Key_Code) #char "0", primary);
        expect(was);
        expect_equal(zoom, 1.0);

        zoom, was = zoom_after_key(1.5, cast(Key_Code) #char "=", plain);
        expect(!was);
        expect_equal(zoom, 1.5);

        zoom, was = zoom_after_key(1.5, cast(Key_Code) #char "=", with_alt);
        expect(!was);

        zoom, was = zoom_after_key(1.5, cast(Key_Code) #char "A", primary);
        expect(!was);
        expect_equal(zoom, 1.5);
    } @test
}
