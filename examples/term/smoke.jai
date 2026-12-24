check :: (ok: bool, message: string) {
    if !ok {
        print("term smoke failed: %\n", message);
        exit(1);
    }
}

smoke :: (frame_path: string) {
    #if OS == .MACOS || OS == .LINUX {
        app: App;
        ok := Term.start_session(*app.session, "/bin/sh", "stty size; printf '\\033[2J\\033[Hfirst\\r\\n\\033[31mred\\033[0m\\r\\n'; printf '\\033[?1049hhidden\\033[?1049l'; printf '\\033]2;PTY smoke\\007'; printf '\\033[4;1Hdone'", 40, 8);

        check(ok, "real PTY opens");
        defer Term.close_session(*app.session);

        for 0..999 {
            Term.pump(*app.session);
            if Term.finished(*app.session) break;
            sleep_milliseconds(2);
        }

        check(Term.finished(*app.session) && app.session.child.status == 0, "child exits and output drains");
        first := Term.row_text(*app.session.grid, 0);
        last := Term.row_text(*app.session.grid, 3);

        defer free(first);
        defer free(last);
        check(begins_with(first, "first") && begins_with(last, "done"), "PTY final grid snapshot");
        check(app.session.grid.cells[40].attr.fg == Term.palette(1), "SGR survives PTY reads");
        check(app.session.grid.title == "PTY smoke" && !app.session.grid.alternate, "OSC and alternate screen");
        smoke_input_and_resize();
        ui := headless(.{ width = 500, height = 240, system_fonts = true });

        defer free(*ui);
        mount(*ui, *app, build_terminal);
        frame(*ui);
        frame(*ui);
        check(ui.draw.cmds.count > 20, "offscreen display list includes the cells");

        glyphs := 0;
        for ui.draw.cmds if it.kind == .GLYPH glyphs += 1;

        check(glyphs > 0, "FreeType rasterized visible glyphs");

        if frame_path.count {
            renderer := create_offscreen_renderer(500, 240);
            if !renderer {
                check(!missing_device("gpu", "GPU offscreen PNG"), "GPU offscreen PNG");
            } else {
                image := render_to_image(renderer, *ui, rgb(17, 17, 17));

                defer array_free(image.pixels);
                defer close(renderer);
                check(image.pixels.count == 500 * 240 * 4, "GPU readback size");
                at := (170 * 500 + 300) * 4;

                // A blank cell takes the panel the terminal sits in.
                push_ui(*ui);
                panel := Color_Space.to_srgba8(theme().panel);

                pop_ui();

                check(image.pixels[at] == panel.r && image.pixels[at + 1] == panel.g && image.pixels[at + 2] == panel.b, "GPU blank cell background pixel");
                check(write_screenshot(*ui, frame_path), "write offscreen PNG");
            }
        }

        app.session.selection_start = Term.shown_cell(*app.session, 0);
        app.session.selection_end = Term.shown_cell(*app.session, 4);
        selected := Term.selected_text(*app.session);

        defer free(selected);
        check(selected == "first", "selection copies grid text");
        app.session.grid.bracketed = true;
        Term.paste_text(*app.session, "a\nb");
        check(string.{ app.session.pending.count, app.session.pending.data } == "\x1b[200~a\nb\x1b[201~", "bracketed paste delimiters");
        print("term smoke: PTY, input, resize, grid, attributes, alternate, title, FreeType frame ok\n");
    } else print("skip term smoke: PTY requires macOS or Linux\n");
}

smoke_input_and_resize :: () {
    #if OS == .MACOS || OS == .LINUX {
        app: App;
        ok := Term.start_session(*app.session, "/bin/sh", "stty -echo; printf ready; read line; printf '\\033[2J\\033[H'; stty size; printf '%s' \"$line\"", 40, 8);

        check(ok, "input PTY opens");
        defer Term.close_session(*app.session);
        ready := false;

        for 0..999 {
            Term.pump(*app.session);

            if app.session.grid.cells[4].code == #char "y" {
                ready = true;
                break;
            }

            sleep_milliseconds(2);
        }

        check(ready, "child is ready for input");
        check(Term.resize(*app.session, 37, 9), "resize PTY");
        Term.send_input(*app.session, "hello world\n");

        for 0..999 {
            Term.pump(*app.session);
            if Term.finished(*app.session) break;
            sleep_milliseconds(2);
        }

        check(app.session.child.exited && app.session.child.status == 0, "input child exits");
        size := Term.row_text(*app.session.grid, 0);
        input := Term.row_text(*app.session.grid, 1);

        defer free(size);
        defer free(input);
        check(begins_with(size, "9 37"), "child sees resized dimensions");
        check(begins_with(input, "hello world"), "queued input reaches the child once");
    }
}
