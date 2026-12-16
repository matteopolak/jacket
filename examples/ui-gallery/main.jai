// A tour of the UI library's widgets in one window: buttons, a checkbox, a text field, a list,
// tabs, a split with a scrolling pane and a small code editor. The widgets are declared once in
// `build`; what changes afterwards lives in signals that labels, tabs and list items read. Native only (it needs a window and a
// GPU). Run it with `jaic examples/ui-gallery/main.jai -interp` or build and run it.
//
//     jaic examples/ui-gallery/main.jai -interp -- --screenshot gallery.png
//
// writes a PNG of the first frame instead of opening a window; `-- --frames 30` closes the window
// after 30 frames.

#import "Basic";
#import "Extensions/UI";

Gallery :: struct {
    count: *Signal(int);
    dark: *Signal(bool);
    tab: *Signal(int);
    selected: *Signal(int);
    split: *Signal(float);
    visitor: *Signal(string); // what is typed in the name field
    name: Text_Edit;
    code: Text_Edit;
}

// A tab or a list row: the gallery and which one it is. Made with `scoped_new`, so it lives as
// long as the widget that uses it.
Pick :: struct {
    gallery: *Gallery;
    index: int;
}

FRUIT :: string.["Apple", "Banana", "Cherry", "Date", "Elderberry", "Fig", "Grape", "Honeydew", "Kiwi", "Lemon", "Mango", "Nectarine"];
TABS :: string.["Widgets", "Editor"];

build :: (g: *Gallery) {
    g.count = create_signal(0);
    g.dark = create_signal(true);
    g.tab = create_signal(0);
    g.selected = create_signal(0);
    g.split = create_signal(220.0);
    g.visitor = create_signal("");

    for column() {
        for tab_bar() {
            for name, i: TABS {
                pick := scoped_new(Pick);
                pick.gallery = g;
                pick.index = i;

                tab(name, .{
                    active = source(pick, (p: *Pick) -> bool {
                        return get(p.gallery.tab) == p.index;
                    }),
                    on_select = handler(pick, (p: *Pick) {
                        set(p.gallery.tab, p.index);
                    }),
                });
            }
        }

        show(g, (g: *Gallery) -> bool {
            return get(g.tab) == 0;
        }, widgets, editor);
    }
}

widgets :: (g: *Gallery) {
    for pane: split(.HORIZONTAL, g.split) {
        if pane == 0 {
            for scroll(.{ grow = 1, padding = 6 }) {
                for fruit, i: FRUIT {
                    pick := scoped_new(Pick);
                    pick.gallery = g;
                    pick.index = i;

                    list_item(fruit, .{
                        selected = source(pick, (p: *Pick) -> bool {
                            return get(p.gallery.selected) == p.index;
                        }),
                        on_click = handler(pick, (p: *Pick) {
                            set(p.gallery.selected, p.index);
                        }),
                    });
                }
            }
        } else {
            for column(.{ gap = 10, padding = 16 }) {
                label("Widgets", .{ size = 22 });
                label_with(g, (g: *Gallery) -> string {
                    return tprint("You picked %", FRUIT[get(g.selected)]);
                }, .{ muted = true });

                for row(.{ gap = 8, align = .CENTER }) {
                    label_with(g, (g: *Gallery) -> string {
                        return tprint("Clicked % times", get(g.count));
                    });
                    button("Click me", .{ variant = .PRIMARY, on_click = handler(g, (g: *Gallery) {
                        set(g.count, peek(g.count) + 1);
                    }) });

                    show(g, (g: *Gallery) -> bool {
                        return get(g.count) > 0;
                    }, (g: *Gallery) {
                        button("Reset", .{ on_click = handler(g, (g: *Gallery) {
                            set(g.count, 0);
                        }) });
                    });
                }

                checkbox(g.dark, "Dark theme", handler(g, (g: *Gallery) {
                    set_theme(default_theme(ifx peek(g.dark) then Theme_Mode.DARK else Theme_Mode.LIGHT));
                }));

                for row(.{ gap = 8, align = .CENTER }) {
                    label("Name");
                    text_field(*g.name, .{
                        placeholder = "Type here",
                        grow = 1,
                        on_change = handler(g, (g: *Gallery) {
                            set(g.visitor, contents(*g.name));
                        }),
                    });
                }

                label_with(g, (g: *Gallery) -> string {
                    name := get(g.visitor);
                    return tprint("Hello, %!", ifx name.count then name else "stranger");
                });
            }
        }
    }
}

editor :: (g: *Gallery) {
    text_editor(*g.code, .{ line_numbers = true });
}

main :: () {
    args := get_command_line_arguments();
    gallery: Gallery;

    defer free(*gallery.name);
    defer free(*gallery.code);
    gallery.name.single_line = true;
    set_contents(*gallery.code, "// An editor widget:\n// type, select, undo (Cmd+Z) and scroll.\n\nmain :: () {\n    print(\"Hello, UI!\\n\");\n}\n");

    if args.count >= 3 && args[1] == "--screenshot" {
        ui := headless(.{ width = 720, height = 440, scale = 2, system_fonts = true });

        defer free(*ui);

        mount(*ui, *gallery, build);
        frame(*ui);

        if !write_screenshot(*ui, args[2]) {
            print("could not write %\n", args[2]);
            exit(1);
        }

        print("wrote %\n", args[2]);

        return;
    }

    frames := 0;
    if args.count >= 3 && args[1] == "--frames" frames = string_to_int(args[2]);

    if !run_app(.{ title = "UI gallery", width = 720, height = 440, frame_limit = frames }, *gallery, build) exit(1);
}
