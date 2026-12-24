// Menus, context menus, the menu bar and the drop-down: opening, keys, hover, picking, dismissing.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Menu_Probe :: struct {
        ui: UI_State;
        picked: [..] string;
        closes: int;
        level: *Signal(int);
        menu: Popup;
    }

    probe_pick :: (probe: *Menu_Probe, name: string) {
        array_add(*probe.picked, name);
    }

    menu_probe_start :: (probe: *Menu_Probe) {
        probe.ui = headless(.{ width = 400, height = 300 });
        frame(*probe.ui);
    }

    menu_probe_free :: (probe: *Menu_Probe) {
        array_free(probe.picked);
        free(*probe.ui);
    }

    open_test_menu :: (probe: *Menu_Probe, keyboard: bool = false) {
        recent: [2] Menu_Entry = .[
            .{ label = "Scene A", on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "scene a");
            }) },
            .{ label = "Scene B", on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "scene b");
            }) }
        ];

        items: [6] Menu_Entry = .[
            .{ label = "New", shortcut = "Ctrl+N", icon = .FILE, on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "new");
            }) },
            .{ label = "Open", on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "open");
            }) },
            .{ label = "Locked", enabled = false, on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "locked");
            }) },
            menu_separator(),
            .{ label = "Show Grid", checked = true, on_select = handler(probe, (p: *Menu_Probe) {
                probe_pick(p, "grid");
            }) },
            .{ label = "Recent", submenu = recent }
        ];

        probe.menu = open_menu(*probe.ui, items, .{ 20, 20, 60, 20 }, .{ keyboard = keyboard, on_close = handler(probe, (p: *Menu_Probe) {
            p.closes += 1;
        }) });
        frame(*probe.ui);
        frame(*probe.ui);
    }

    highlighted :: (ui: *UI_State, label: string) -> bool {
        return find_label(ui, label).style.background.a > 0;
    }

    hover :: (ui: *UI_State, label: string) {
        row := find_label(ui, label);
        send_mouse_move(ui, row.rect.x + 4, row.rect.y + row.rect.h / 2);
        frame(ui);
        frame(ui);
    }

    menus_show_labels_shortcuts_checks_and_separators :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        expect(find_label(*probe.ui, "New") != null);
        expect(find_label(*probe.ui, "Ctrl+N") != null);
        expect_equal(find_label(*probe.ui, "Show Grid").value, "checked");
        expect_equal(find_label(*probe.ui, "New").value, "");
        expect(find_role(*probe.ui, .SEPARATOR) != null);
        expect_equal(find_role(*probe.ui, .MENU_ITEM, 0).role, Node_Role.MENU_ITEM);

        // Below the anchor.
        expect(popup_node(probe.menu).rect.y >= 40);
        // Rows of one menu share its width.
        expect_equal(find_label(*probe.ui, "New").rect.w, find_label(*probe.ui, "Open").rect.w);
    } @test

    clicking_an_item_runs_it_after_closing_the_menu :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        click(*probe.ui, find_label(*probe.ui, "Open"));
        frame(*probe.ui);

        expect_equal(probe.picked.count, 1);
        expect_equal(probe.picked[0], "open");
        expect(!is_open(probe.menu));
        expect_equal(probe.closes, 1);
        expect(find_label(*probe.ui, "Open") == null);
    } @test

    disabled_items_and_separators_cannot_be_picked :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        click(*probe.ui, find_label(*probe.ui, "Locked"));
        frame(*probe.ui);
        expect_equal(probe.picked.count, 0);
        expect(is_open(probe.menu));
        hover(*probe.ui, "Locked");
        expect(!highlighted(*probe.ui, "Locked"));
    } @test

    hovering_highlights_an_item :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        hover(*probe.ui, "Open");
        expect(highlighted(*probe.ui, "Open"));
        expect(!highlighted(*probe.ui, "New"));

        hover(*probe.ui, "New");
        expect(highlighted(*probe.ui, "New"));
        expect(!highlighted(*probe.ui, "Open"));
    } @test

    arrow_keys_move_skipping_disabled_items_and_wrap :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe, keyboard = true);

        expect(highlighted(*probe.ui, "New"));

        send_key(*probe.ui, .ARROW_DOWN);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "Open"));

        // "Locked" is disabled and the separator is not an item: next is "Show Grid".
        send_key(*probe.ui, .ARROW_DOWN);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "Show Grid"));

        send_key(*probe.ui, .ARROW_DOWN);
        send_key(*probe.ui, .ARROW_DOWN);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "New"));

        send_key(*probe.ui, .ARROW_UP);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "Recent"));

        send_key(*probe.ui, .HOME);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "New"));
        send_key(*probe.ui, .END);
        frame(*probe.ui);
        expect(highlighted(*probe.ui, "Recent"));
    } @test

    enter_picks_the_highlighted_item :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe, keyboard = true);

        send_key(*probe.ui, .ARROW_DOWN);
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);

        expect_equal(probe.picked.count, 1);
        expect_equal(probe.picked[0], "open");
        expect(!is_open(probe.menu));
    } @test

    escape_closes_the_menu_without_picking :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe, keyboard = true);

        send_key(*probe.ui, .ESCAPE);
        frame(*probe.ui);
        expect(!is_open(probe.menu));
        expect_equal(probe.picked.count, 0);
        expect_equal(probe.closes, 1);
    } @test

    a_click_outside_closes_the_menu :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        click_at(*probe.ui, 350, 250);
        frame(*probe.ui);
        expect(!is_open(probe.menu));
        expect_equal(probe.picked.count, 0);
    } @test

    submenus_open_on_hover_and_close_when_another_item_is_hovered :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        expect(find_label(*probe.ui, "Scene A") == null);
        hover(*probe.ui, "Recent");
        frame(*probe.ui);

        scene := find_label(*probe.ui, "Scene A");

        expect(scene != null);
        recent := find_label(*probe.ui, "Recent");

        expect(scene.rect.x >= recent.rect.x + recent.rect.w - 8);

        hover(*probe.ui, "Open");
        frame(*probe.ui);
        expect(find_label(*probe.ui, "Scene A") == null);
        expect(is_open(probe.menu));
    } @test

    picking_in_a_submenu_closes_everything :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe);

        hover(*probe.ui, "Recent");
        frame(*probe.ui);

        // Moving across to the submenu keeps it open.
        hover(*probe.ui, "Scene B");
        expect(find_label(*probe.ui, "Scene B") != null);
        click(*probe.ui, find_label(*probe.ui, "Scene B"));
        frame(*probe.ui);

        expect_equal(probe.picked.count, 1);
        expect_equal(probe.picked[0], "scene b");
        expect(!is_open(probe.menu));
        expect_equal(open_popup_count(*probe.ui), 0);
    } @test

    right_opens_a_submenu_and_left_and_escape_close_it :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);
        open_test_menu(*probe, keyboard = true);

        send_key(*probe.ui, .END);
        send_key(*probe.ui, .ARROW_RIGHT);
        frame(*probe.ui);
        frame(*probe.ui);
        expect(find_label(*probe.ui, "Scene A") != null);
        expect(highlighted(*probe.ui, "Scene A"));
        expect_equal(open_popup_count(*probe.ui), 2);

        send_key(*probe.ui, .ARROW_LEFT);
        frame(*probe.ui);
        expect(find_label(*probe.ui, "Scene A") == null);
        expect(is_open(probe.menu));

        send_key(*probe.ui, .ARROW_RIGHT);
        frame(*probe.ui);
        frame(*probe.ui);
        send_key(*probe.ui, .ESCAPE);
        frame(*probe.ui);
        expect(find_label(*probe.ui, "Scene A") == null);
        expect(is_open(probe.menu));

        send_key(*probe.ui, .ARROW_RIGHT);
        frame(*probe.ui);
        frame(*probe.ui);
        send_key(*probe.ui, .ARROW_DOWN);
        send_key(*probe.ui, .ENTER);
        frame(*probe.ui);
        expect_equal(probe.picked.count, 1);
        expect_equal(probe.picked[0], "scene b");
        expect_equal(open_popup_count(*probe.ui), 0);
    } @test

    context_menus_open_at_the_pointer :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);

        send_mouse_move(*probe.ui, 120, 90);
        frame(*probe.ui);

        items: [1] Menu_Entry = .[.{ label = "Delete", on_select = handler(*probe, (p: *Menu_Probe) {
            probe_pick(p, "delete");
        }) }];

        probe.menu = context_menu(*probe.ui, items);
        frame(*probe.ui);
        frame(*probe.ui);

        node := popup_node(probe.menu);

        expect_equal(node.rect.x, 120.0);
        expect_equal(node.rect.y, 90.0);

        click(*probe.ui, find_label(*probe.ui, "Delete"));
        frame(*probe.ui);
        expect_equal(probe.picked[0], "delete");
    } @test

    context_menus_near_the_edge_stay_inside_the_window :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        defer menu_probe_free(*probe);

        send_mouse_move(*probe.ui, 395, 295);
        frame(*probe.ui);

        items: [2] Menu_Entry = .[.{ label = "Delete" }, .{ label = "Rename" }];

        probe.menu = context_menu(*probe.ui, items);
        frame(*probe.ui);
        frame(*probe.ui);

        node := popup_node(probe.menu);

        expect(node.rect.x + node.rect.w <= 400);
        expect(node.rect.y + node.rect.h <= 300);
    } @test

    // ---- the menu bar ----

    Bar_Probe :: struct {
        ui: UI_State;
        picked: [..] string;
        grid: bool;
    }

    bar_fill :: (data: *void, items: *[..] Menu_Entry) {
        probe := cast(*Bar_Probe) data;
        array_add(items, .{ label = "Show Grid", checked = probe.grid });
    }

    bar_start :: (probe: *Bar_Probe) {
        probe.ui = headless(.{ width = 400, height = 300 });

        mount(*probe.ui, probe, (p: *Bar_Probe) {
            file: [2] Menu_Entry = .[
                .{ label = "New Scene", on_select = handler(p, (p: *Bar_Probe) {
                    array_add(*p.picked, "new scene");
                }) },
                .{ label = "Quit" }
            ];
            edit: [1] Menu_Entry = .[.{ label = "Undo" }];
            menus: [3] Menu_Bar_Menu = .[
                .{ label = "File", items = file },
                .{ label = "Edit", items = edit },
                .{ label = "View", fill = bar_fill, data = p }
            ];

            for column() {
                menu_bar(menus);
            }
        });
        frame(*probe.ui);
    }

    bar_free :: (probe: *Bar_Probe) {
        array_free(probe.picked);
        free(*probe.ui);
    }

    menu_bar_opens_on_click_and_switches_on_hover :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        expect(find_label(ui, "File") != null && find_label(ui, "Edit") != null);
        expect(find_label(ui, "New Scene") == null);

        // Moving over a title opens nothing while no menu is open.
        send_mouse_move(ui, find_label(ui, "Edit").rect.x + 2, find_label(ui, "Edit").rect.y + 2);
        frame(ui);
        expect(find_label(ui, "Undo") == null);

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "New Scene") != null);
        file := find_label(ui, "File");

        expect(find_label(ui, "New Scene").rect.y >= file.rect.y + file.rect.h);

        send_mouse_move(ui, find_label(ui, "Edit").rect.x + 2, find_label(ui, "Edit").rect.y + 2);
        frame(ui);
        frame(ui);
        expect(find_label(ui, "New Scene") == null);
        expect(find_label(ui, "Undo") != null);
        expect_equal(open_popup_count(ui), 1);
    } @test

    clicking_the_open_title_or_outside_closes_the_bar_menu :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Quit") != null);

        click(ui, find_label(ui, "File"));
        frame(ui);
        expect(find_label(ui, "Quit") == null);

        // Closed: hovering another title opens nothing, and a click opens that title's menu.
        send_mouse_move(ui, find_label(ui, "Edit").rect.x + 2, find_label(ui, "Edit").rect.y + 2);
        frame(ui);
        expect(find_label(ui, "Undo") == null);

        click(ui, find_label(ui, "Edit"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Undo") != null);

        click_at(ui, 350, 250);
        frame(ui);
        expect_equal(open_popup_count(ui), 0);
    } @test

    clicking_another_title_switches_the_open_bar_menu :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Quit") != null);

        click(ui, find_label(ui, "Edit"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Quit") == null);
        expect(find_label(ui, "Undo") != null);
        expect_equal(open_popup_count(ui), 1);

        // Moving to another title switches again, and the click that follows keeps that menu open.
        send_mouse_move(ui, find_label(ui, "File").rect.x + 2, find_label(ui, "File").rect.y + 2);
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Quit") != null && find_label(ui, "Undo") == null);

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Quit") != null);

        // A second click on the open title closes it.
        click(ui, find_label(ui, "File"));
        frame(ui);
        expect_equal(open_popup_count(ui), 0);

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);

        // A press on the bar's empty end closes the menu like any press outside it.
        bar := find_role(ui, .MENU_BAR);

        click_at(ui, bar.rect.x + bar.rect.w - 4, bar.rect.y + bar.rect.h / 2);
        frame(ui);
        expect_equal(open_popup_count(ui), 0);
    } @test

    left_and_right_switch_menus_in_the_bar :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        open_menu_bar_menu(find_role(ui, .MENU_BAR), 0);
        frame(ui);
        frame(ui);
        expect(find_label(ui, "New Scene") != null);

        send_key(ui, .ARROW_RIGHT);
        frame(ui);
        frame(ui);
        expect(find_label(ui, "Undo") != null);
        expect(find_label(ui, "New Scene") == null);

        send_key(ui, .ARROW_LEFT);
        send_key(ui, .ARROW_LEFT);
        frame(ui);
        frame(ui);
        // Left from File wraps round to View.
        expect(find_label(ui, "Show Grid") != null);

        send_key(ui, .ESCAPE);
        frame(ui);
        expect_equal(open_popup_count(ui), 0);
    } @test

    bar_menus_can_be_filled_when_they_open :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        click(ui, find_label(ui, "View"));
        frame(ui);
        frame(ui);
        expect_equal(find_label(ui, "Show Grid").value, "");

        send_key(ui, .ESCAPE);
        frame(ui);
        probe.grid = true;

        click(ui, find_label(ui, "View"));
        frame(ui);
        frame(ui);
        expect_equal(find_label(ui, "Show Grid").value, "checked");
    } @test

    bar_item_picks_run_their_handler :: () {
        probe: Bar_Probe;

        bar_start(*probe);
        defer bar_free(*probe);
        ui := *probe.ui;

        click(ui, find_label(ui, "File"));
        frame(ui);
        frame(ui);
        click(ui, find_label(ui, "New Scene"));
        frame(ui);

        expect_equal(probe.picked.count, 1);
        expect_equal(probe.picked[0], "new scene");
        expect_equal(open_popup_count(ui), 0);
    } @test

    // ---- the drop-down ----

    Combo_Probe :: struct {
        ui: UI_State;
        index: *Signal(int);
        changes: int;
    }

    combo_start :: (probe: *Combo_Probe) {
        probe.ui = headless(.{ width = 400, height = 300 });

        mount(*probe.ui, probe, (p: *Combo_Probe) {
            p.index = signal(1);
            choices: [3] string = .["Low", "Medium", "High"];

            for column(.{ padding = 20, align = .START }) {
                dropdown(choices, p.index, .{ on_change = handler(p, (p: *Combo_Probe) {
                    p.changes += 1;
                }) });
            }
        });
        frame(*probe.ui);
    }

    dropdowns_show_the_choice_and_open_a_list_to_pick_another :: () {
        probe: Combo_Probe;

        combo_start(*probe);
        defer free(*probe.ui);
        ui := *probe.ui;

        box := find_role(ui, .COMBO_BOX);

        expect_equal(box.value, "Medium");
        expect(find_label(ui, "Medium") != null);
        expect(find_label(ui, "High") == null);

        click(ui, box);
        frame(ui);
        frame(ui);

        // The list opens under the box, as wide as the box, with the current choice checked.
        list := find_role(ui, .MENU);

        expect(list.rect.y >= box.rect.y + box.rect.h);
        expect(list.rect.w >= box.rect.w);
        expect_equal(find_role(ui, .MENU_ITEM, 1).value, "checked");

        click(ui, find_label(ui, "High"));
        frame(ui);
        frame(ui);

        expect_equal(peek(probe.index), 2);
        expect_equal(probe.changes, 1);
        expect_equal(find_role(ui, .COMBO_BOX).value, "High");
        expect_equal(open_popup_count(ui), 0);
    } @test

    dropdowns_work_from_the_keyboard :: () {
        probe: Combo_Probe;

        combo_start(*probe);
        defer free(*probe.ui);
        ui := *probe.ui;

        click(ui, find_role(ui, .COMBO_BOX));
        frame(ui);
        frame(ui);
        send_key(ui, .ESCAPE);
        frame(ui);
        expect_equal(open_popup_count(ui), 0);

        // Focused by the click: Down opens it with the current choice highlighted.
        send_key(ui, .ARROW_DOWN);
        frame(ui);
        frame(ui);
        expect_equal(open_popup_count(ui), 1);

        send_key(ui, .ARROW_UP);
        send_key(ui, .ENTER);
        frame(ui);
        frame(ui);
        expect_equal(peek(probe.index), 0);
    } @test

    clicking_an_open_dropdown_closes_it :: () {
        probe: Combo_Probe;

        combo_start(*probe);
        defer free(*probe.ui);
        ui := *probe.ui;

        click(ui, find_role(ui, .COMBO_BOX));
        frame(ui);
        frame(ui);
        expect_equal(open_popup_count(ui), 1);

        click(ui, find_role(ui, .COMBO_BOX));
        frame(ui);
        frame(ui);
        expect_equal(open_popup_count(ui), 0);
        expect_equal(peek(probe.index), 1);
        expect_equal(probe.changes, 0);
    } @test

    a_dropdown_keeps_the_layout_its_caller_sets :: () {
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);

        Probe :: struct {
            index: *Signal(int);
        }

        probe: Probe;

        mount(*ui, *probe, (p: *Probe) {
            p.index = signal(0);
            choices: [2] string = .["Point", "Spot"];

            for row(.{ align = .START }) {
                node := dropdown(choices, p.index);
                s := node.style;
                s.grow = 1;
                s.height = 30;
                set_style(node, s);
            }
        });
        frame(*ui);

        // Hovering runs the look again; the layout the caller asked for stays.
        combo := find_role(*ui, .COMBO_BOX);

        send_mouse_move(*ui, combo.rect.x + 10, combo.rect.y + 5);
        frame(*ui);
        frame(*ui);
        combo = find_role(*ui, .COMBO_BOX);
        expect(interaction_of(combo).hovered);
        expect_equal(combo.style.grow, 1.0);
        expect_equal(combo.rect.h, 30.0);
    } @test

    menus_left_open_are_freed_with_the_ui :: () {
        probe: Menu_Probe;

        menu_probe_start(*probe);
        open_test_menu(*probe);
        hover(*probe.ui, "Recent");
        frame(*probe.ui);
        menu_probe_free(*probe);
    } @test

    Removable :: struct {
        show: *Signal(bool);
        index: *Signal(int);
    }

    removing_a_dropdown_closes_its_menu :: () {
        form: Removable;
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *form, (f: *Removable) {
            f.show = signal(true);
            f.index = signal(0);

            for column() {
                show(f, (f: *Removable) -> bool {
                    return get(f.show);
                }, (f: *Removable) {
                    choices: [2] string = .["Low", "High"];
                    dropdown(choices, f.index);
                });
            }
        });
        frame(*ui);
        click(*ui, find_role(*ui, .COMBO_BOX));
        frame(*ui);
        frame(*ui);
        expect(find_label(*ui, "High") != null);

        set(form.show, false);
        frame(*ui);
        frame(*ui);

        expect_equal(open_popup_count(*ui), 0);
        expect(find_label(*ui, "High") == null);
    } @test

    removing_a_menu_bar_closes_its_menu :: () {
        form: Removable;
        ui := headless(.{ width = 400, height = 300 });

        defer free(*ui);
        mount(*ui, *form, (f: *Removable) {
            f.show = signal(true);

            for column() {
                show(f, (f: *Removable) -> bool {
                    return get(f.show);
                }, (f: *Removable) {
                    file: [1] Menu_Entry = .[.{ label = "New" }];
                    menus: [1] Menu_Bar_Menu = .[.{ label = "File", items = file }];
                    menu_bar(menus);
                });
            }
        });
        frame(*ui);
        click(*ui, find_label(*ui, "File"));
        frame(*ui);
        frame(*ui);
        expect(find_label(*ui, "New") != null);

        set(form.show, false);
        frame(*ui);
        frame(*ui);

        expect_equal(open_popup_count(*ui), 0);
        send_key(*ui, .ARROW_RIGHT);
        frame(*ui);
        send_key(*ui, .ESCAPE);
        frame(*ui);
        expect(find_label(*ui, "New") == null);
    } @test
}
