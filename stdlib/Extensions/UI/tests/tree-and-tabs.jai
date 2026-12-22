// The tree view and the tab strip: rows from a model, selection, expansion, clicks, right clicks and only the rows in view.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Files :: struct {
        names: [4] string = .["src", "main.jai", "notes.txt", "logo.png"];
        folder: [4] bool = .[true, false, false, false];
        selected: *Signal(int);
        opened: *Signal(bool);
        activated: int;
        on_chevron: bool;
        menu: int;
        decorated: int;
    }

    start_tree :: (ui: *UI_State, files: *Files) {
        mount(ui, files, (f: *Files) {
            f.selected = signal(0);
            f.opened = signal(false);

            model := Tree_Model.{ data = f };

            model.count = (data: *void) -> int {
                return 4;
            };

            model.item = (data: *void, index: int) -> Tree_Item {
                f := cast(*Files) data;
                icon := file_icon(f.names[index], f.folder[index]);

                return .{ key = cast(u64) index + 1, label = f.names[index], description = ifx f.folder[index] then "folder" else "file", depth = ifx index == 0 then 0 else 1, icon = icon, open_icon = ifx f.folder[index] then Icon.FOLDER_OPEN else .NONE, icon_color = icon_tint(icon), expandable = f.folder[index] };
            };

            model.selected = (data: *void, key: u64) -> bool {
                f := cast(*Files) data;
                return get(f.selected) == cast(int) key;
            };

            model.expanded = (data: *void, key: u64) -> bool {
                f := cast(*Files) data;
                return key == 1 && get(f.opened);
            };

            model.activate = (data: *void, key: u64, on_chevron: bool) {
                f := cast(*Files) data;

                f.activated = cast(int) key;
                f.on_chevron = on_chevron;
                set(f.selected, cast(int) key);
            };

            model.context = (data: *void, key: u64) {
                f := cast(*Files) data;
                f.menu = cast(int) key;
            };

            model.decorate = (data: *void, key: u64, row: *Node) {
                f := cast(*Files) data;
                f.decorated += 1;
            };

            tree_view(model);
        });
    }

    rows_show_icons_selection_and_the_chevron_state :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        files: Files;

        start_tree(*ui, *files);
        frame(*ui);

        folder := find_label(*ui, "folder src");

        expect(folder != null);
        expect(find_label(*ui, "file main.jai") != null);
        expect_equal(files.decorated, 4);
        expect_equal(folder.children.count, 3);
        expect(folder.children[0].role == .ICON);
        expect_equal(find_label(*ui, "file main.jai").value, "");

        // A click reports the row; the selection follows what the program does with it.
        click(*ui, find_label(*ui, "file notes.txt"));
        frame(*ui);

        expect_equal(files.activated, 3);
        expect(!files.on_chevron);
        expect_equal(find_label(*ui, "file notes.txt").value, "selected");

        // The program changes what is expanded; the folder row's chevron and icon follow.
        set(files.opened, true);
        frame(*ui);

        expect(find_label(*ui, "CHEVRON_DOWN") != null);
        expect(find_label(*ui, "FOLDER_OPEN") != null);
    } @test

    a_click_on_the_chevron_says_so :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        files: Files;

        start_tree(*ui, *files);
        frame(*ui);

        folder := find_label(*ui, "folder src");

        send_mouse_move(*ui, folder.rect.x + theme_padding() + 6, folder.rect.y + folder.rect.h / 2);
        send_mouse_down(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        expect_equal(files.activated, 1);
        expect(files.on_chevron);

        send_mouse_move(*ui, folder.rect.x + folder.rect.w - 10, folder.rect.y + folder.rect.h / 2);
        send_mouse_down(*ui);
        send_mouse_up(*ui);
        frame(*ui);

        expect(!files.on_chevron);
    } @test

    theme_padding :: () -> float {
        return default_theme().padding;
    }

    a_right_click_reports_the_row :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        files: Files;

        start_tree(*ui, *files);
        frame(*ui);

        row := find_label(*ui, "file logo.png");

        send_mouse_move(*ui, row.rect.x + 40, row.rect.y + row.rect.h / 2);
        send_mouse_down(*ui, .RIGHT);
        send_mouse_up(*ui, .RIGHT);
        frame(*ui);

        expect_equal(files.menu, 4);
    } @test

    Docs :: struct {
        names: [3] string = .["a.txt", "b.jai", "c.md"];
        shown: *Signal(int);
        saved: *Signal(bool);
        closed: int;
        menu: int;
    }

    start_tabs :: (ui: *UI_State, docs: *Docs) {
        mount(ui, docs, (d: *Docs) {
            d.shown = signal(1);
            d.saved = signal(false);

            model := Tab_Strip_Model.{ data = d };

            model.count = (data: *void) -> int {
                return 3;
            };

            model.item = (data: *void, index: int) -> Tab_Item {
                d := cast(*Docs) data;
                return .{ key = cast(u64) index + 1, label = d.names[index], icon = file_icon(d.names[index]), icon_color = file_tint(d.names[index]) };
            };

            model.active = (data: *void, key: u64) -> bool {
                d := cast(*Docs) data;
                return get(d.shown) == cast(int) key;
            };

            model.dirty = (data: *void, key: u64) -> bool {
                d := cast(*Docs) data;
                return key == 2 && get(d.saved);
            };

            model.select = (data: *void, key: u64) {
                d := cast(*Docs) data;
                set(d.shown, cast(int) key);
            };

            model.close = (data: *void, key: u64) {
                d := cast(*Docs) data;
                d.closed = cast(int) key;
            };

            model.context = (data: *void, key: u64) {
                d := cast(*Docs) data;
                d.menu = cast(int) key;
            };

            tab_strip(model);
        });
    }

    folders_read_like_files :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        files: Files;

        start_tree(*ui, *files);
        frame(*ui);

        folder := find_label(*ui, "folder src");
        file := find_label(*ui, "file main.jai");
        name := folder.children[folder.children.count - 1];
        other := file.children[file.children.count - 1];

        expect(name.text_style.font == weighted(.SANS, .REGULAR));
        expect(name.text_style.font == other.text_style.font);
        expect_equal(name.text_style.color, other.text_style.color);
        expect_equal(name.text_style.color, default_theme().text);
    } @test

    the_active_tab_has_a_pill_and_no_accent_rule :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        docs: Docs;

        start_tabs(*ui, *docs);
        frame(*ui);
        frame(*ui);

        active := find_label(*ui, "a.txt");
        other := find_label(*ui, "b.jai");

        expect_equal(active.style.highlight.a, 0.0);
        expect(active.style.background.a > other.style.background.a);
    } @test

    tab_icons_take_the_tint_of_their_file :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);
        push_ui(*ui);
        defer pop_ui();

        docs: Docs;

        start_tabs(*ui, *docs);
        frame(*ui);
        frame(*ui);

        found_jai := false;
        found_md := false;

        for cmd: ui.draw.cmds {
            found_jai = found_jai || cmd.color == file_tint("b.jai");
            found_md = found_md || cmd.color == file_tint("c.md");
        }

        expect(found_jai);
        expect(found_md);
        expect(file_tint("b.jai") != file_tint("c.md"));
    } @test

    tabs_select_close_and_report_right_clicks :: () {
        ui := headless(.{ width = 400, height = 100 });

        defer free(*ui);

        docs: Docs;

        start_tabs(*ui, *docs);
        frame(*ui);

        expect_equal(find_label(*ui, "a.txt").value, "selected");

        click(*ui, find_label(*ui, "b.jai"));
        frame(*ui);

        expect_equal(find_label(*ui, "b.jai").value, "selected");
        expect_equal(find_label(*ui, "a.txt").value, "");

        // The close button is the last child of its tab.
        tab := find_label(*ui, "c.md");

        click(*ui, tab.children[tab.children.count - 1]);
        frame(*ui);
        expect_equal(docs.closed, 3);

        send_mouse_move(*ui, tab.rect.x + 8, tab.rect.y + tab.rect.h / 2);
        send_mouse_down(*ui, .RIGHT);
        send_mouse_up(*ui, .RIGHT);
        frame(*ui);
        expect_equal(docs.menu, 3);
    } @test

    // The middle of a row's letters, halfway between capital and lowercase height, from the baseline the draw puts them on.
    text_middle :: (ui: *UI_State, node: *Node) -> float {
        metrics := font_metrics(*ui.text, node.text_style.font, node.text_style.size);
        run := shaped_run(*ui.text, "H", node.text_style);
        small := shaped_run(*ui.text, "x", node.text_style);
        capital := (run.glyphs[0].glyph.top + small.glyphs[0].glyph.top) / 2 / ui.text.scale;
        baseline := node.rect.y + node.style.padding + node.style.padding_y + optical_shift(ui, node.text_style) + metrics.ascent;

        return baseline - capital / 2;
    }

    // A tree whose second row is a name being typed: "src", the field (inside src), "main.jai".
    Naming :: struct {
        edit: Text_Edit;
        error: string;
        submitted: int;
        cancelled: int;
        clicked: int;
    }

    start_naming :: (ui: *UI_State, naming: *Naming) {
        mount(ui, naming, (n: *Naming) {
            model := Tree_Model.{ data = n };

            model.count = (data: *void) -> int {
                return 3;
            };

            model.item = (data: *void, index: int) -> Tree_Item {
                n := cast(*Naming) data;

                if index == 1 return .{ key = 99, depth = 1, icon = .FILE, edit = *n.edit, error = n.error };
                if index == 0 return .{ key = 1, label = "src", description = "folder", icon = .FOLDER, expandable = true };

                return .{ key = 3, label = "main.jai", description = "file", depth = 1, icon = .FILE };
            };

            model.activate = (data: *void, key: u64, on_chevron: bool) {
                n := cast(*Naming) data;
                n.clicked += 1;
            };

            model.submit = (data: *void, key: u64) {
                n := cast(*Naming) data;
                n.submitted += 1;
            };

            model.cancel = (data: *void, key: u64) {
                n := cast(*Naming) data;
                n.cancelled += 1;
            };

            tree_view(model);
        });
    }

    an_editing_row_holds_a_field_between_its_neighbours :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        naming: Naming;

        defer free(*naming.edit);

        start_naming(*ui, *naming);
        frame(*ui);
        frame(*ui);

        field := find_role(*ui, .TEXT_FIELD);
        folder := find_label(*ui, "folder src");
        file := find_label(*ui, "file main.jai");

        expect(field != null);
        expect(ui.focus == field);
        expect(field.rect.y >= folder.rect.y + folder.rect.h - 1);
        expect(field.rect.y + field.rect.h <= file.rect.y + 1);

        // The field sits inside the folder: right of the folder's own icon.
        expect(field.rect.x > folder.rect.x + 14);
    } @test

    enter_submits_and_escape_cancels_an_editing_row :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        naming: Naming;

        defer free(*naming.edit);

        start_naming(*ui, *naming);
        frame(*ui);
        frame(*ui);

        send_text(*ui, "new.jai");
        frame(*ui);
        expect(contents(*naming.edit) == "new.jai");
        expect(naming.submitted == 0 && naming.cancelled == 0);

        send_key(*ui, .ENTER);
        frame(*ui);
        expect(naming.submitted == 1 && naming.cancelled == 0);

        send_key(*ui, .ESCAPE);
        frame(*ui);
        expect(naming.submitted == 1 && naming.cancelled == 1);
    } @test

    clicking_away_cancels_an_editing_row :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        naming: Naming;

        defer free(*naming.edit);

        start_naming(*ui, *naming);
        frame(*ui);
        frame(*ui);

        click(*ui, find_label(*ui, "file main.jai"));
        frame(*ui);

        expect(naming.cancelled == 1 && naming.submitted == 0);
        expect(naming.clicked == 1);
    } @test

    an_editing_rows_error_shows_under_its_field_in_the_error_colour :: () {
        ui := headless(.{ width = 300, height = 200 });

        defer free(*ui);

        naming: Naming;

        defer free(*naming.edit);

        naming.error = "main.jai already exists";
        start_naming(*ui, *naming);
        frame(*ui);
        frame(*ui);

        field := find_role(*ui, .TEXT_FIELD);
        message := find_label(*ui, "main.jai already exists");

        expect(message != null);
        expect(message.rect.y >= field.rect.y + field.rect.h - 1);
        expect(message.text_style.color == ui.theme_cell.value.error);
    } @test

    text_is_centred_on_its_row_and_its_icon :: () {
        ui := headless(.{ width = 300, height = 200, system_fonts = true });

        defer free(*ui);

        files: Files;

        start_tree(*ui, *files);
        frame(*ui);

        for name: string.["folder src", "file main.jai", "file notes.txt"] {
            row := find_label(*ui, name);
            caption := row.children[row.children.count - 1];
            icon_node := row.children[row.children.count - 2];

            row_middle := row.rect.y + row.rect.h / 2;
            icon_middle := icon_node.rect.y + icon_node.rect.h / 2;

            expect(abs(text_middle(*ui, caption) - row_middle) <= 1, name);
            expect(abs(icon_middle - row_middle) <= 1, name);
        }

        // The same rule centres a tab's caption.
        docs: Docs;
        tabs := headless(.{ width = 400, height = 100, system_fonts = true });

        defer free(*tabs);

        start_tabs(*tabs, *docs);
        frame(*tabs);

        tab := find_label(*tabs, "b.jai");
        tab_caption := tab.children[1];

        expect(abs(text_middle(*tabs, tab_caption) - (tab.rect.y + tab.rect.h / 2)) <= 1);
    } @test
}
