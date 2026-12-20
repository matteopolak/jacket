// The vector icon set: every icon draws, stays inside its square and keeps strokes on whole device pixels.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    every_icon_emits_draw_commands :: () {
        ui := headless();

        defer free(*ui);

        none := ui.draw.cmds.count;

        draw_icon(*ui, .NONE, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, none);

        count := 0;

        for kind: 1..cast(int) Icon.TERMINAL {
            before := ui.draw.cmds.count;

            draw_icon(*ui, cast(Icon) kind, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));

            if ui.draw.cmds.count == before print("icon % drew nothing\n", cast(Icon) kind);

            expect(ui.draw.cmds.count > before);
            count += 1;
        }

        expect(count >= 100);
    } @test

    icons_stay_inside_their_square :: () {
        for size: float.[16, 24, 40] {
            ui := headless(.{ scale = 2 });

            defer free(*ui);

            for kind: 1..cast(int) Icon.TERMINAL {
                reset_draw_list(*ui.draw);
                draw_icon(*ui, cast(Icon) kind, .{ 10, 10, size, size }, rgb(255, 255, 255));

                for cmd: ui.draw.cmds {
                    // Arcs record the box of their whole circle, which is only a bound.
                    if cmd.kind == .POLYGON_DATA || cmd.kind == .ARC continue;

                    // Shape bounds include a point of anti-aliasing padding.
                    slack := 2.5;
                    ok := cmd.rect.x >= 10 - slack && cmd.rect.y >= 10 - slack && cmd.rect.x + cmd.rect.w <= 10 + size + slack && cmd.rect.y + cmd.rect.h <= 10 + size + slack;

                    if !ok print("icon % at size % leaves its square: % % % %\n", cast(Icon) kind, size, cmd.rect.x, cmd.rect.y, cmd.rect.w, cmd.rect.h);

                    expect(ok);
                }
            }
        }
    } @test

    jai_files_get_the_jai_logo :: () {
        expect(file_icon("a.jai") == .JAI_FILE);
        expect(file_icon("src/Main.JAI") == .JAI_FILE);
        expect(file_icon("a.rs") == .SCRIPT);

        ui := headless();

        defer free(*ui);
        push_ui(*ui);
        defer pop_ui();

        expect(file_tint("a.jai") == icon_tint(.JAI_FILE));
        expect(file_tint("a.jai") != icon_tint(.SCRIPT));
    } @test

    the_jai_logo_fills_its_box_at_every_size :: () {
        for scale: float.[1, 2, 3] {
            for size: float.[13, 16, 20, 24] {
                ui := headless(.{ scale = scale });

                defer free(*ui);

                draw_icon(*ui, .JAI_FILE, .{ 10, 10, size, size }, rgb(255, 255, 255));

                left := 1000.0;
                top := 1000.0;
                right := -1000.0;
                bottom := -1000.0;
                polygons := 0;

                for cmd: ui.draw.cmds {
                    if cmd.kind != .POLYGON continue;

                    polygons += 1;
                    left = min(left, cmd.rect.x);
                    top = min(top, cmd.rect.y);
                    right = max(right, cmd.rect.x + cmd.rect.w);
                    bottom = max(bottom, cmd.rect.y + cmd.rect.h);
                }

                expect(polygons > 3);

                // The pieces cover most of the height, inside the box (a point of anti-aliasing padding each side).
                expect(top >= 10 - 1.5 && bottom <= 10 + size + 1.5 && left >= 10 - 1.5 && right <= 10 + size + 1.5);
                expect(bottom - top > size * 0.8);
                expect(right - left > size * 0.4);
            }
        }
    } @test

    strokes_are_whole_device_pixels :: () {
        for scale: float.[1, 1.5, 2, 3] {
            ui := headless(.{ scale = scale });

            defer free(*ui);

            draw_icon(*ui, .PLUS, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));

            for cmd: ui.draw.cmds {
                if cmd.kind != .LINE continue;

                device := cmd.radius * 2 * scale;
                expect(abs(device - floor(device + 0.5)) < 0.001);
                expect(device >= 1);
            }
        }
    } @test

    straight_lines_sit_on_pixel_centres :: () {
        ui := headless();

        defer free(*ui);

        draw_icon(*ui, .MINUS, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));

        line := ui.draw.cmds[0];

        expect(line.kind == .LINE);

        // A 2 pixel line is centred on a pixel boundary, so its edges are whole pixels.
        top := line.uv.y - line.radius;

        expect(abs(top - floor(top + 0.5)) < 0.001);
    } @test

    a_mark_inside_a_frame_stays_centred :: () {
        for scale: float.[1, 1.5, 2, 3] {
            for size: 12..24 {
                ui := headless(.{ scale = scale });

                defer free(*ui);

                draw_icon(*ui, .ADD_COMPONENT, .{ 0, 0, xx size, xx size }, rgb(255, 255, 255));

                box := ui.draw.cmds[0];
                upright := ui.draw.cmds[1];
                across := ui.draw.cmds[2];

                expect(box.kind == .RECT && upright.kind == .LINE && across.kind == .LINE);

                expect(abs(box.rect.x + box.rect.w / 2 - upright.uv.x) < 0.001);
                expect(abs(box.rect.y + box.rect.h / 2 - across.uv.y) < 0.001);

                // The frame keeps whole-pixel edges.
                right := (box.rect.x + box.rect.w) * scale;

                expect(abs(right - floor(right + 0.5)) < 0.001);
            }
        }
    } @test

    the_icon_widget_sizes_itself_and_follows_the_theme :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for row(.{ gap = 4, align = .START }) {
                icon(.PLAY);
                icon(.GEAR, .{ size = 32 });
                icon(.EYE, .{ color = rgb(255, 0, 0) });
            }
        });
        frame(*ui);

        first := find_role(*ui, .ICON, 0);
        second := find_role(*ui, .ICON, 1);
        third := find_role(*ui, .ICON, 2);

        expect_equal(first.rect.w, 16.0);
        expect_equal(second.rect.w, 32.0);
        expect(first.cmds.count > 0 && second.cmds.count > 0);
        expect_equal(third.cmds[0].color.r, 1.0);
        expect_equal(third.cmds[0].color.g, 0.0);

        before := first.cmds[0].color;

        set_theme(*ui, default_theme(.LIGHT));
        frame(*ui);
        expect(first.cmds[0].color != before);
    } @test

    redo_is_undo_mirrored :: () {
        ui := headless();

        defer free(*ui);

        draw_icon(*ui, .UNDO, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));
        undo_count := ui.draw.cmds.count;

        draw_icon(*ui, .REDO, .{ 0, 0, 16, 16 }, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, undo_count * 2);
    } @test

    icon_buttons_click_and_show_their_icon :: () {
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);
        clicks := 0;

        mount(*ui, *clicks, (n: *int) {
            for row(.{ gap = 8, padding = 8, align = .START }) {
                button("", .{ icon = .PLAY, tooltip = "Play", on_click = handler(n, (n: *int) {
                    n.* += 1;
                }) });
                button("Save", .{ icon = .SAVE, variant = .PRIMARY });
                button("Off", .{ icon = .STOP, enabled = false, on_click = handler(n, (n: *int) {
                    n.* += 10;
                }) });
            }
        });
        frame(*ui);

        play := find_label(*ui, "PLAY");

        expect(play != null && play.role == .BUTTON);
        expect_equal(play.tooltip, "Play");
        expect(find_role(*ui, .ICON, 0).cmds.count > 0);

        click(*ui, play);
        frame(*ui);
        expect_equal(clicks, 1);

        click(*ui, find_label(*ui, "Off"));
        frame(*ui);
        expect_equal(clicks, 1);

        // An icon button is square-ish; with a caption it is wider.
        expect(find_label(*ui, "Save").rect.w > play.rect.w);
    } @test

    icon_buttons_draw_their_icon_in_the_button_colour :: () {
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for row(.{ padding = 8, gap = 8, align = .START }) {
                button("", .{ icon = .PLAY });
                button("", .{ icon = .PLAY, enabled = false });
                button("", .{ icon = .PLAY, variant = .PRIMARY });
            }
        });
        frame(*ui);

        normal := find_role(*ui, .ICON, 0).cmds[0].color;
        disabled := find_role(*ui, .ICON, 1).cmds[0].color;
        primary := find_role(*ui, .ICON, 2).cmds[0].color;

        expect(normal != disabled);
        expect(normal != primary);
        expect_equal(primary, default_theme().accent_text);
    } @test

    tabs_can_carry_an_icon :: () {
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for tab_bar() {
                tab("Scene", true, .{ icon = .CUBE });
                tab("Plain", false);
            }
        });
        frame(*ui);

        // The icon is one more child before the caption.
        expect_equal(find_label(*ui, "Scene").children.count, find_label(*ui, "Plain").children.count + 1);
        expect(find_label(*ui, "Scene").children[0].role == .ICON);
    } @test

    list_items_can_carry_an_icon_and_a_chevron :: () {
        ui := headless(.{ width = 300, height = 100 });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            list_item("src", true, .{ icon = .FOLDER, icon_color = icon_tint(.FOLDER), disclosure = .CLOSED });
            list_item("main.jai", false, .{ icon = .SCRIPT, disclosure = .LEAF });
            list_item("plain");
        });
        frame(*ui);

        row := find_label(*ui, "src");

        expect_equal(row.value, "selected");
        expect_equal(row.children.count, 3);
        expect(row.children[0].role == .ICON);
        expect_equal(find_label(*ui, "main.jai").value, "");
        expect_equal(find_label(*ui, "plain").children.count, 0);

        // Both rows have a chevron's room, so their captions line up.
        expect_equal(find_label(*ui, "main.jai").children[2].rect.x, row.children[2].rect.x);

        set_disclosure(row, .OPEN);
        set_item_icon(row, .FOLDER_OPEN, icon_tint(.FOLDER_OPEN));
        frame(*ui);

        expect(find_label(*ui, "CHEVRON_DOWN") != null);
        expect(find_label(*ui, "FOLDER_OPEN") != null);
    } @test

    file_icons_follow_the_extension :: () {
        expect(file_icon("main.jai") == .JAI_FILE);
        expect(file_icon("dir/Logo.PNG") == .IMAGE);
        expect(file_icon("a.wav") == .WAVEFORM);
        expect(file_icon("a.ttf") == .FONT);
        expect(file_icon("a.wgsl") == .SHADER);
        expect(file_icon("notes.txt") == .FILE);
        expect(file_icon("Makefile") == .FILE_BLANK);
        expect(file_icon("dir.d/Makefile") == .FILE_BLANK);
        expect(file_icon("a.verylongextension") == .FILE_BLANK);
        expect(file_icon("") == .FILE_BLANK);
        expect(file_icon("src", true) == .FOLDER);
        expect(file_icon("src", true, true) == .FOLDER_OPEN);
    } @test
}
