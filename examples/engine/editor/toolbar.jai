// The bar under the menu bar: the scene's name on the left, play, pause and step in the middle,
// undo, redo and the network popup on the right. And the status bar along the bottom: the play
// state, the selection, the last console message and the frame rate.

// The state of the game as the toolbar names it.
play_state_text :: (ed: *Editor) -> string {
    if #complete ed.game.state == {
        case .PLAYING; return "Playing";
        case .PAUSED; return "Paused";
        case .EDITING; return "Editing";
    }
}

// Hosts on the port in the network field (7777 when it is not a number).
toolbar_net_host :: (ed: *Editor) {
    port, ok := string_to_int(contents(*ed.net_field));
    error := editor_net_host(ed, ifx ok then port else 7777);
    ed.net_message = error;
}

// Joins the address in the network field.
toolbar_net_join :: (ed: *Editor) {
    ed.net_message = editor_net_join(ed, contents(*ed.net_field));
}

// The scene's display name: its file's name without the folder, "Untitled" before it is saved.
scene_title :: (ed: *Editor) -> string {
    if !ed.scene_path.count return "Untitled";

    name := ed.scene_path;
    slash := find_index_from_right(name, "/");

    if slash >= 0 name = slice(name, slash + 1, name.count - slash - 1);

    return name;
}

// Play, pause and step as one group of icon buttons; play becomes stop while the game runs.
build_play_controls :: (ed: *Editor) {
    each(ed, (ed: *Editor) -> int {
        get(ed.structure_signal);
        return 1;
    }, (ed: *Editor, index: int) -> u64 {
        return cast(u64) ed.game.state + 1;
    }, (ed: *Editor, item: *Each_Item) {
        t := theme();
        playing := is_playing(ed);
        paused := ed.game.state == .PAUSED;

        group := Node_Style.{ gap = 2, padding = 2, radius = t.radius, background = with_alpha(t.text, 0.04), align = .CENTER };

        for row(group) {
            play := button("", .{ variant = ifx playing then Button_Variant.PRIMARY else .SUBTLE, icon = ifx playing then Icon.STOP else .PLAY, tooltip = ifx playing then "Stop (Ctrl+P)" else "Play (Ctrl+P)", on_click = handler(ed, toggle_play) });

            set_label(play, ifx playing then "Stop" else "Play");

            pause := button("", .{ variant = ifx paused then Button_Variant.PRIMARY else .SUBTLE, icon = .PAUSE, tooltip = "Pause (Ctrl+Shift+P)", on_click = handler(ed, (ed: *Editor) {
                if ed.game.state == .PAUSED editor_play(ed);
                else editor_pause(ed);
            }) });

            set_label(pause, "Pause");

            step := button("", .{ variant = .SUBTLE, icon = .STEP, tooltip = "Step one frame", on_click = handler(ed, (ed: *Editor) {
                editor_step(ed);
            }) });

            set_label(step, "Step");
        }
    });
}

network_clicked :: (ed: *Editor) {
    if is_open(ed.network_popup) {
        close_popup(ed.network_popup);
        return;
    }

    if !ed.network_button return;

    ed.network_popup = popup(ed.ui, ed.network_button.rect, ed, (ed: *Editor) {
        for column(.{ gap = 8, padding = 12, width = 280 }) {
            for row(.{ gap = 6, align = .CENTER }) {
                icon(.GLOBE, .{ size = theme().control_size, muted = true });
                label("Multiplayer");
                spacer();
                label(ed, (ed: *Editor) -> string {
                    get(ed.frame_signal);
                    return editor_net_status(ed);
                }, .{ muted = true, size = small_size() });
            }

            text_field(*ed.net_field, .{ font = .SANS, placeholder = "port, or host:port to join" });

            for row(.{ gap = 6 }) {
                button("Host", .{ variant = .PRIMARY, grow = 1, on_click = handler(ed, toolbar_net_host) });
                button("Join", .{ grow = 1, on_click = handler(ed, toolbar_net_join) });
                button("Leave", .{ variant = .SUBTLE, grow = 1, on_click = handler(ed, (ed: *Editor) {
                    editor_net_stop(ed);
                }) });
            }

            label(ed, (ed: *Editor) -> string {
                get(ed.frame_signal);
                return ed.net_message;
            }, .{ muted = true, size = small_size() });
        }
    }, .{ placement = .BELOW });
}

// Builds the toolbar row.
build_toolbar :: (ed: *Editor) {
    t := theme();
    bar := Node_Style.{ height = 36, padding_x = 8, background = t.surface, border_color = with_alpha(t.outline, 0.6) };

    for stack(bar) {
        for row(.{ gap = 4, align = .CENTER }) {
            icon(.SCENE, .{ size = theme().icon_size + 2, muted = true });
            label(ed, (ed: *Editor) -> string {
                get(ed.structure_signal);
                get(ed.values_signal);
                if scene_is_dirty(ed) return tprint("%  •", scene_title(ed));
                return scene_title(ed);
            });

            spacer();

            button("", .{ variant = .SUBTLE, icon = .UNDO, tooltip = "Undo (Ctrl+Z)", on_click = handler(ed, (ed: *Editor) {
                undo(ed);
            }) });
            button("", .{ variant = .SUBTLE, icon = .REDO, tooltip = "Redo (Ctrl+Y)", on_click = handler(ed, (ed: *Editor) {
                redo(ed);
            }) });
            separator();
            ed.network_button = button("", .{ variant = .SUBTLE, icon = .GLOBE, tooltip = "Multiplayer: host or join", on_click = handler(ed, network_clicked) });
            set_label(ed.network_button, "Network");
        }

        for row(.{ justify = .CENTER, align = .CENTER }) build_play_controls(ed);
    }
}

// The status bar's text for the selection.
selection_text :: (ed: *Editor) -> string {
    count := ed.selection.count;
    if count == 0 return tprint("% entities", scene_entities(*ed.game.world).count);
    if count == 1 return display_name(*ed.game.world, ed.primary);
    return tprint("% selected", count);
}

// Builds the status bar along the bottom of the window.
build_status_bar :: (ed: *Editor) {
    t := theme();

    for row(.{ height = 24, gap = 8, padding_x = 10, align = .CENTER, background = t.surface }) {
        state := widget(.LEAF, .CUSTOM, .{ width = 8, height = 8 });
        state.paint_data = ed;
        state.paint = (ui: *UI_State, node: *Node) {
            ed := cast(*Editor) node.paint_data;

            get(ed.structure_signal);
            t := theme();
            color := t.text_muted;

            if ed.game.state == .PLAYING color = t.success;
            if ed.game.state == .PAUSED color = t.warning;

            draw_circle(ui, .{ node.rect.x + 4, node.rect.y + 4 }, 4, color);
        };

        label(ed, (ed: *Editor) -> string {
            get(ed.structure_signal);
            return play_state_text(ed);
        }, .{ size = small_size(), muted = true });

        label("·", .{ size = small_size(), muted = true });

        label(ed, (ed: *Editor) -> string {
            get(ed.structure_signal);
            return selection_text(ed);
        }, .{ size = small_size(), muted = true });

        label(ed, (ed: *Editor) -> string {
            get(ed.console_signal);
            line := last_console_line(ed);
            if !line.count return ""; // no separator before nothing
            return tprint("·   %", line);
        }, .{ size = small_size(), muted = true, grow = 1 });

        label(ed, (ed: *Editor) -> string {
            frame := get(ed.frame_signal);
            if (frame % 30 == 0 || ed.shown_fps == 0) && ed.last_frame_dt > 0 ed.shown_fps = cast(int) (1 / ed.last_frame_dt + 0.5);
            if ed.shown_fps == 0 return "";
            return tprint("% fps", ed.shown_fps);
        }, .{ size = small_size(), muted = true });
    }
}

// The newest console line, for the status bar ("" when none).
last_console_line :: (ed: *Editor) -> string {
    if !log_entries.count return "";
    return log_entries[log_entries.count - 1].text;
}
