# UI

`Extensions/UI` is a user interface library for desktop programs. It opens its own windows, draws with [WebGPU](webgpu.md) and shapes text with [Font](font.md), so an app looks the same on macOS, Linux and Windows. Use it for tools, editors and games' menus. It also runs with no window at all, for tests.

There are four parts to know:

- widgets, such as `label`, `button`, `text_field` and `text_editor`, placed in `row`, `column` and `scroll` containers;
- signals, which hold the values the screen depends on;
- the app loop, `run_app`, which waits for input and redraws what changed;
- themes, which decide every colour and size.

You build the widgets once and they stay. From then on only the parts that read a changed signal run again, so you don't describe the whole screen on every frame. [How the UI updates](ui-reactive.md) explains the model, [Widgets](ui-widgets.md) covers docking, menus, trees and the other larger pieces, and [`examples/editor`](../../examples/editor/README.md) is a full application.

## A small app

This program is a to-do list: a field to type in, a button, and a list that grows.

```jai no_run
#import "Basic";
#import "Extensions/UI";

Todo :: struct {
    items: [..] string;
    changed: *Signal(int); // bumped when `items` changes
    entry: Text_Edit;
}

add_item :: (app: *Todo) {
    text := contents(*app.entry);
    if !text return;

    array_add(*app.items, copy_string(text));
    set_contents(*app.entry, "");
    set(app.changed, peek(app.changed) + 1);
}

build :: (app: *Todo) {
    app.changed = signal(0);

    for column(.{ gap = 8, padding = 16 }) {
        label(app, (app: *Todo) -> string {
            get(app.changed);
            return tprint("% to do", app.items.count);
        });

        for row(.{ gap = 8 }) {
            text_field(*app.entry, .{ placeholder = "Add a task", grow = 1, on_submit = handler(app, add_item) });
            button("Add", .{ on_click = handler(app, add_item) });
        }

        each(app, (app: *Todo) -> int { get(app.changed); return app.items.count; },
             (app: *Todo, item: *Each_Item) { label(app.items[peek(item.index)]); });
    }
}

main :: () {
    app: Todo;
    run_app(.{ title = "To do", width = 360, height = 320 }, *app, build);
}
```

`build` runs once. The label and the list read `app.changed`, so adding an item updates just those two. Pressing Enter in the field does the same as pressing the button.

A program that opens a window needs wgpu-native. Release archives ship it, and in a checkout `python3 tools/bindings/fetch_wgpu_native.py` fetches it. For a screenshot of the widget gallery, run `jaic examples/ui-gallery/main.jai -interp -- --screenshot out.png`.

## The app and its windows

`run_app(options, app, build)` returns when the main window closes. Besides `title`, `width` and `height`, `App_Options` takes `theme`, `fonts`, `menus`, `title_bar`, `frame_limit` and `gpu`. The loop sleeps while there's nothing to do, so an idle window uses no CPU.

To ask before closing, call `set_close_handler(ui, MAIN_WINDOW, close_handler(data, proc))` on a UI that you pass to `run_app`. A `false` from `proc` keeps the app running, and `close(ui, MAIN_WINDOW)` ends it once you have the answer.

`open_window(ui, options, app, build)` opens another window and returns its `Window_Id`. Each window has its own widgets, focus and input, and all share signals, the theme and the GPU. `close(ui, id)` closes one at the end of the frame, so a handler can close its own window, and `Window_Options.on_close` can refuse a user's close. `set_zoom(ui, zoom)` zooms every window, from 0.25 to 4, without changing the sizes your handlers see.

With `title_bar = .INTEGRATED` your top row takes the place of the title bar, on macOS and Windows; Linux keeps the system's. Put `title_leading_inset()` before your first item to clear the macOS traffic lights and `window_controls()` at the end for the Windows buttons, and use `title_drag_area()` for empty space that drags the window, or `mark_window_drag(node)` for a whole row. Clickable widgets in that row stay clickable. [Desktop](desktop.md#integrated-title-bar) handles the resize edges on Windows.

`App_Options.menus` installs a native menu bar. A pick arrives as the item's shortcut key, or, for an item without one, as a `COMMAND` event carrying its `action`.

## State

`signal(value)` holds a value. `get` reads it and records who read it, `peek` reads without recording and `set` writes. `memo` caches a value derived from others, `effect` runs again when what it read changes, and `after(seconds, handler)` runs something later. All of them belong to the widget or branch being built, and are freed with it.

What reads a signal is what gets redone. A `label(data, proc)` rebuilds its text, `bind(node, data, proc)` sets any property again, `show` builds or removes a branch, `each` adds and removes rows by key and `virtual_list` does the same for long lists, building only what is visible. [How the UI updates](ui-reactive.md) covers each. One rule catches people out: `get` tracks only inside one of those procedures, so a `get` written directly in `build` reads once and never updates.

## Layout and input

Rows and columns share leftover space among children by `grow` and place them with `align` and `justify`, and `scroll` clips. Sizes are in points. A container is a `for` block, so its body runs in your scope; if your own loop variable is `it`, give one of the two another name.

Widgets report through handlers, `handler(data, proc)`, passed as `on_click`, `on_change` or `on_submit`; there are no return values to poll. For anything else, `node.on_input` sees a widget's raw events, and `ui.on_key` sees every key first, for shortcuts. Tab and Shift+Tab move the focus, and text editors and terminals keep Tab for themselves.

## Text

`text_field` is one line and `text_editor` is many, with line numbers, syntax highlighting through `Editor_Options.highlight` and underlines through `set_marks`. Both edit a `Text_Edit` that you own, which has a [text buffer](text-buffer.md), caret and undo history; `contents` and `set_contents` read and write it. Selection, the clipboard, right-to-left text and input methods work without anything from you. Two editors on one `Text_Edit` share its caret and scroll; to give each view its own, call `share_text(view, owner)` on a second `Text_Edit`, and free views before their owner.

Fonts are the system's, and `JAI_UI_FONT` and `JAI_UI_MONO_FONT` override them. If no usable font is found, `run_app` returns false and gives the reason.

A label too wide for its cell ends in "…". `Text_Options.wrap_width` makes a wrapping paragraph instead.

## Themes

`set_theme(ui, theme)` repaints every window. `default_theme(mode)` has `.DARK`, `.LIGHT`, `.MIDNIGHT` and `.HIGH_CONTRAST`, `scaled_theme(theme, factor)` enlarges every length and `editor_theme(mode)` is a little larger than the default, for editors. Colours are named by role, including syntax colours and the sixteen terminal colours.

`bundled_themes()` lists Jacket Dark and Light, Catppuccin Mocha and Latte, Dracula, Nord, Gruvbox Dark, Tokyo Night, One Dark and Solarized Dark and Light, and `bundled_theme(id)` returns one, with whether the id exists. Save the `id` in your settings. Licences for the third-party palettes are beside them in `stdlib/Extensions/UI/themes/`. `theme_to_json` and `theme_from_json(text, base)` read and write theme files, taking colours as `"#RRGGBB"` or `"#RRGGBBAA"`, and any field left out keeps its value from `base`.

Text comes in three sizes: `caption_size` (11) for chips and section labels, `font_size` (13) for body text and `title_size` (15, semibold) for headers. `Text_Options` picks a colour level with `strong`, `secondary`, `muted` and `accent`, and a `weight`.

Colours in code are [`Color`](color.md) values: `rgb(r, g, b, a)` takes ordinary sRGB bytes.

## Testing without a window

Because the tree is kept, a test can build it with no window or GPU, click in it and look. `headless` makes such a UI, with synthetic fonts of fixed size, so layout doesn't depend on a font file:

```jai
#import "Basic";
#import "Extensions/UI";

Todo :: struct {
    items: [..] string;
    changed: *Signal(int);
    empty: *Signal(bool);
}

build :: (app: *Todo) {
    app.changed = signal(0);
    app.empty = signal(false);
    for column(.{ gap = 4 }) {
        each(app, (app: *Todo) -> int { get(app.changed); return app.items.count; },
             (app: *Todo, i: int) -> u64 { return hash_of(app.items[i]); },
             (app: *Todo, item: *Each_Item) { label(app.items[peek(item.index)]); });
        show(app, (app: *Todo) -> bool { return get(app.empty); },
             (app: *Todo) { empty_note("nothing left to do"); });
    }
}

hash_of :: (text: string) -> u64 {
    value: u64 = 14695981039346656037;
    for text value = (value ^ it) * 1099511628211;
    return value;
}

main :: () {
    app: Todo;
    array_add(*app.items, "milk", "eggs");

    ui := headless(.{ width = 200, height = 120 });
    defer free(*ui);
    mount(*ui, *app, build);
    frame(*ui);
    print("%", layout_dump(*ui));

    array_insert_at(*app.items, "tea", 0);
    set(app.changed, 1);
    reset_stats(*ui);
    frame(*ui);
    print("% created\n", ui.stats.nodes_created);

    array_reset(*app.items);
    set(app.changed, 2);
    set(app.empty, true);
    frame(*ui);
    print("%", layout_dump(*ui));
}
```

```text
GROUP [0 0 200 120]
  GROUP [0 0 200 120]
    TEXT "milk" [0 0 200 16]
    TEXT "eggs" [0 20 200 16]
2 created
GROUP [0 0 200 120]
  GROUP [0 0 200 120]
    TEXT "nothing left to do" [0 0 200 32]
```

`layout_dump` writes the tree with roles, text and rectangles, which `expect_snapshot` can hold in a test. `click`, `find_label` and `find_role` stand in for a user, `send_mouse_*`, `send_key` and `send_text` queue events, and `ui.now` is the UI's clock, which a test advances instead of sleeping. `ui.stats` counts what a frame did, such as `nodes_created` and `nodes_painted`, so a test can check that a change redid only what it should. `render_to_image` and `write_screenshot` draw a headless UI offscreen; set `system_fonts = true` for that, because the synthetic fonts have no glyphs.
