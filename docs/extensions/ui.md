# UI

`Extensions/UI` is a native user interface library with its own window, rendering on [WebGPU](webgpu.md), FreeType text, input routing, layout and a tree of widgets that's kept between frames. A program builds the widgets once, and from then on signals decide what changes, so there's no per-frame description of the whole interface to rebuild and compare. The model is written up in [ui-reactive](ui-reactive.md), and [`examples/editor`](../../examples/editor/README.md) is a full application on top of it.

```jai no_run
#import "Basic";
#import "Extensions/UI";

Counter :: struct { count: *Signal(int); }

build :: (app: *Counter) {
    app.count = signal(0);
    for column(.{ gap = 8, padding = 16 }) {
        label(app, (app: *Counter) -> string { return tprint("Clicked % times", get(app.count)); });
        button("Click me", .{ on_click = handler(app, (app: *Counter) { set(app.count, peek(app.count) + 1); }) });
    }
}

main :: () {
    app: Counter;
    run_app(.{ title = "Counter", width = 320, height = 200 }, *app, build);
}
```

`App_Options` also takes `theme`, `fonts`, `frame_limit` and `menus`. A program that opens a window needs wgpu-native, which release archives ship; in a checkout `tools/bindings/fetch_wgpu_native.py` fetches it. To screenshot the gallery, run `jaic examples/ui-gallery/main.jai -interp -- --screenshot out.png`.

Closing the window ends `run_app`. To ask first, give the window a handler with `set_close_handler(ui, MAIN_WINDOW, close_handler(data, proc))` before `run_app`, on a UI you pass it: a `false` keeps the app running, and `close(ui, MAIN_WINDOW)` ends it once the answer is in.

## Signals and frames

`mount(ui, app, build)` runs `build` once. Each `frame(ui)` then runs queued input, due timers and changed effects, lays out and paints only what changed, and reports whether the display list differs. `run_app` calls it only when `needs_frame` says there's something to do (input, a timer, a changed signal, a resize), so an idle window sleeps.

`signal(value)` makes a value, `get` reads it and records who read it, `peek` reads without recording, and `set` writes. `memo` caches a derived value and recomputes it once per change, and `effect` runs again when something it read changes. A cycle, a write inside a memo or an effect that never settles is reported as a `Reactive_Error` in `errors` and stops there. Everything a build creates belongs to the current owner and is freed with it, newest first, so removing a widget also removes its signals, effects and timers.

What reads a signal is what gets redone:

- `label(data, proc)` makes a text node whose text is rebuilt when a signal that `proc` read changes. `bind(node, data, proc)` calls `proc(data, node)` again on such a change, to set any property, as with `set_text(node, text)` for a button.
- `show(data, when, when_true, when_false)` builds a branch while a condition holds.
- `each(data, count, key, row)` builds a row per key, keeps a row's nodes when the list reorders and frees them when the key leaves. `virtual_list` is `each` for long lists: it scrolls by itself and builds only the rows in view.

Containers are `for` blocks, `for row(.{ gap = 8 }) { ... }` being a `for_expansion` over what `row` returns, so the body runs once, in your scope. Events arrive at handlers, where `handler(data, proc)` pairs a procedure with its data and widgets take it as `on_click`, `on_change` or `on_submit`. `node.on_input` sees raw events and `ui.on_key` every key first, for shortcuts. There are no return values to poll.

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

`layout_dump` writes the tree with roles, text and rectangles, which `expect_snapshot` can hold in a test. `click`, `find_label` and `find_role` stand in for a user, `send_mouse_*`, `send_key` and `send_text` queue events, and `ui.now` is the UI's clock, which a test advances instead of sleeping. `ui.stats` counts what a frame did (`computations`, `nodes_created`, `nodes_destroyed`, `nodes_measured`, `nodes_arranged`, `nodes_painted` and `frames_drawn`), so a test can assert that a change redid only what it should and that an idle frame redid nothing. The module's own tests run this way: `jacket test --path stdlib/Extensions/UI`.

## Layout, paint and input

Layout measures from the bottom up and arranges from the top down. Rows and columns share the leftover space by `grow` and place children with `align` and `justify`, `scroll` containers clip, and sizes are in points. A change that leaves a node's natural size alone stops there, and a node whose rectangle didn't move isn't arranged again. Each node keeps its own draw commands and records them again only when something it read changed.

`send_mouse_*`, `send_scroll`, `send_wheel`, `send_key` and `send_text` queue input. A trackpad's `send_scroll` moves content by as many points, and a mouse wheel notch (`send_wheel`) scrolls three lines of the widget under the pointer (`Node.line_height`). Hit testing uses the rectangles of the previous layout, a click moves the focus to the nearest `focusable` node, and `interaction_of(node)` is a signal of hovered, pressed and focused.

Tab moves the focus to the next focusable widget and Shift+Tab to the previous one, scrolling it into view. An open popup keeps the focus among its own widgets, and a text editor, or a custom widget with `on_input` such as a terminal, keeps Tab for itself. When the window loses the system's focus, the focused widget keeps it: its `on_input` gets `FOCUS_LOST`, the caret is hidden, and typing goes on there when the window comes back.

`theme()` is a tracked read, so only nodes that read it repaint on `set_theme`. `after(seconds, handler)` runs once, on the next frame for a delay of 0, and is cancelled if its owner is freed, and `next_wake` tells `run_app` how long it may sleep. Every node keeps its role, label and value, for tests and a future accessibility export.

## Text

Text comes from [Font](font.md): `ui.text` is a `Text_System`, and a program that calls its procedures imports `Extensions/Font` as well. `load_system_fonts` picks the platform's fonts, which `JAI_UI_FONT` and `JAI_UI_MONO_FONT` override. With no sans or no monospace font it adds none and returns an error text, which makes `run_app` return false with that text and `headless` with `system_fonts` stop. Kerning counts in measuring, drawing, selection and hit testing alike.

`text_field` is a single line and `text_editor` a multi-line editor with line numbers, `Editor_Options.highlight` and `set_marks(edit, marks)` for squiggles. Both draw a `Text_Edit`, which wraps a [`Text_Buffer`](text-buffer.md) with a caret, an anchor and a scroll position, and both repaint when it changes. `handle_key` maps keys onto it. The editor has a vertical scrollbar, and a horizontal one when a line overflows, whose thumb shows the visible share, fades in when the view moves or the pointer is on it, can be dragged, and pages the view when its track is pressed. Diagnostic marks (`underline`) leave a tick on the vertical one even when the thumb has faded. Left and right move the caret as the line shows it (`move_visually`), so in right-to-left text left goes forward, while up and down keep the caret's place on screen and word and line moves follow the order of the text. A highlighted line is shaped as a whole, and a selection across a change of direction is drawn in pieces.

Several widgets may show one `Text_Edit`, and then they share its caret, selection and scroll position. To give each view its own, make each a `Text_Edit` and call `share_text(view, owner)`: they share the text, undo history and version, each keeps its own caret, selection, marks and scroll, and a caret moves with the text when another view edits. Free the views before the owner.

## Native menus and input methods

These need [Desktop](desktop.md). `App_Options.menus` installs a native menu, and a pick arrives as the item's shortcut key, or as a `COMMAND` event carrying `action` when it has none (`send_menu_action` does the same in tests). Text composition arrives as `COMPOSITION` events (`send_composition`): `Text_Edit` shows the marked text over the caret without touching the buffer, and only the commit changes dirty state and undo, replacing the selection in one step, while cancel or losing focus drops it. The focused widget sets `ui.ime_active` and `ui.ime_rect` for the candidate window. A terminal view shows the marked text at the cursor and sends the shell what is committed.

## Widget report

When `JAI_UI_REPORT` names a file, a UI program writes to it what can be clicked and focused each time it settles after a change (and every few frames while it keeps changing), replacing the file whole; `tools/gui_smoke` reads it. It's JSON, version 1, with `version`, `events` (input events applied since the start) and `windows`, each with its system `handle`, `width` and `height` in pixels, `focus` (a widget id or `""`) and `widgets`. A widget has an `id` (roles and labels from the window down), a `kind` (its `Node_Role`), a `label`, a `rect` as `[x, y, width, height]`, a `point` where a click reaches it (`[-1, -1]` if nowhere), both in window pixels, a `state` of `visible`, `clipped` or `covered`, and `flags` among `press`, `focus`, `text`, `scroll`, `context`, `disabled`, `close`, `minimize` and `maximize`.

## Rendering and images

The renderer builds a display list (`draw.jai`) of rectangles, glyph quads and clips, one instance per entry and one draw per clip, with a single WGSL pipeline that draws rounded rectangles as signed distances and samples the atlas for glyphs. Glyph coverage is adjusted by the text colour before blending, so light text on dark keeps the weight it has in linear light, and a target that encodes on write (an sRGB surface) is left alone. `render_to_image` and `write_screenshot` draw offscreen. Give a headless UI `system_fonts = true` for a screenshot, since its synthetic fonts have no glyphs.

`draw_image(ui, rect, image)` stretches borrowed straight-alpha RGBA8 pixels into a rectangle, so keep them alive until presentation or readback finishes. It samples nearest and clamps to the edge, takes destinations and clips in logical points scaled by `ui.text.scale` (scissors round the start down and the end up), and uses `RGBA8Unorm` for uploads and offscreen targets with no sRGB conversion. Colours are [`Color`](color.md): linear light with straight alpha. `rgb(r, g, b, a)` decodes sRGB bytes, and for a hex code import `Extensions/Color` and write `to_linear(hex(0xRRGGBBAA))`. The renderer encodes colours to sRGB for targets that aren't `*_SRGB` (windows and offscreen ones) and passes them through for those that are, so gradients and blending work on encoded values. The shader premultiplies and blends source-over, so readback RGB is premultiplied over a transparent black clear, and alpha stays opaque over an opaque one. `Rendered_Image.pixels` is packed RGBA rows from the top, freed with `array_free`.

`create_offscreen_renderer(width, height, adapter_options = null, gpu = null)` takes optional `WGPURequestAdapterOptions`, such as `forceFallbackAdapter`, and returns null when setup fails.

```sh
python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter
```

That runs the real upload, shader, blending and readback both interpreted and compiled, and needs the native FreeType and wgpu-native libraries; only a missing adapter exits 77, while device and setup failures fail the test. `--test ui-gpu` runs `tests/driven/gpu.jai` the same way, covering the texture pane, shapes, gradients and shadows offscreen, bind-group caching and one GPU shared by two renderers. The module's other tests call no renderer and link without wgpu-native, so a test that draws on a GPU goes in `tests/driven/`. Extend `tests/driven/images.jai` when rendering semantics change, and keep borrowed-buffer and argument checks in `tests/images.jai`. The `images-ui-intel` CI job runs these on macOS x64.

## GPU panes

A `Gpu` is one WebGPU instance, adapter, device and queue, made by `create_gpu(window)` and ended by `close(gpu)`. Pass it as `App_Options.gpu`, or to `create_window_renderer` and `create_offscreen_renderer`, and your program and the UI share the device, so you can render into a texture that the UI then shows. Without one `run_app` makes its own.

`gpu_view(view_signal, options)` is a pane that draws a `WGPUTextureView` you own. Keep the texture alive while the signal holds its view, and call `refresh_gpu_view(node)` after rendering into it again. `options.on_resize` reports the pane's size in physical pixels after a layout changed it, which is when to resize the render target. `options.on_input` gets pointer and key events in pane-local pixels (move, down, up, wheel, key, text and focus lost), and a held button keeps sending moves and the release outside the pane, so a drag can leave it; right and middle buttons count too. The renderer keeps one bind group per view and frees it when the view is no longer drawn, counted in `Renderer_Stats`. `draw_image` uploads once per pixel pointer and size, so pass a `version` when pixels change in place, or the renderer hashes them, and `image_uploads` and `image_cache_hits` show which happened.

## Windows

`open_window(ui, options, app, build)` opens another window on the same UI and returns a `Window_Id`, the first being `MAIN_WINDOW`. Each has its own widgets, size, scale, input, focus and display list and its own `UI_State` (`window_ui(ui, id)`), while all share signals, the theme and the GPU. `close(ui, id)` closes a window at the end of the frame, so a handler may close its own, and closing the main one ends `run_app`. `Window_Options.on_close` runs when the user closes the frame: return false to keep the window, or move its content elsewhere and return true. `run_app` drives every window, sending input to the one it came from, with resizes, moves and scale changes per window.

`set_zoom(ui, zoom)` zooms every window, from 0.25 to 4. A window then lays out `size / zoom` points and `ui.text.scale` is the display's scale times the zoom, so text is rasterized again at the larger size and glyphs are cached by pixel size. `window_scale` stays the display's, `ui_zoom(ui)` reads the zoom, and `run_app` converts the system's pointer positions and window sizes so handlers always see zoomed points. `screen_point`, `window_at`, `window_rect` and `place_window` convert between window and screen positions. A headless UI opens windows too, without an OS window, and `frame_all(ui)` runs them.

## Title bar

`App_Options.title_bar = .INTEGRATED` draws the top row in the UI, under a transparent title bar on macOS and with no system frame on Windows; Linux keeps the system's. `ui.title_insets` holds the space the system keeps (`left` for the macOS traffic lights, `right` for the three Windows buttons, and `height`; zero for `.SYSTEM`), which `title_leading_inset()` and `window_controls()` clear and draw. `title_drag_area()` is empty space that drags the window and `mark_window_drag(node)` makes a whole row do it: a press there moves the window and a double click maximizes it (zooms on macOS, as the system setting says), while anything clickable in the row stays a button. `window_hit_at(ui, x, y)` answers what is at a point (`CAPTION`, `MINIMIZE`, `MAXIMIZE`, `CLOSE` or `CLIENT`). On Windows the resize edges are added by [Desktop](desktop.md#integrated-title-bar), and the maximize button reports `MAXIMIZE` so that Windows 11 shows its snap layouts. The editor's menu bar is its title bar.

## Docking

`create_dock(ui)` makes a dock that lives as long as the UI, `dock_pane(dock, id, title, app, build)` registers a pane under a stable id, and `dock_view(dock)` shows it once in the main window. The user drags a tab to reorder it, to the middle of another group to join it, or to an edge to split the group, with a preview of where it lands. Dropping it outside every window, double clicking the tab or pressing the pop-out button moves the pane to a window of its own, and dropping a tab on a dock or closing that window brings it back.

`dock_save(dock)` and `dock_load(dock, text)` keep the layout as JSON: the splits (axis, which side is flexible and the other side's size), tab groups (pane ids and the active tab) and the windows the dock opened. A pane the text doesn't name is closed, and bad text changes nothing and returns an error message. A split keeps one side's size in points and gives the rest to the other, so resizing the window changes only the flexible side. `dock_central(dock, id)` names the pane (an editor's scene view, say) whose side is flexible, otherwise the larger one is. That central pane shrinks to 200 points, after which the fixed sides around it shrink together, each by the same share of what it has above 60. Dragging a divider sets the fixed side, and a saved layout with a plain `ratio` still loads, taking its sizes from the window it first opens in.

`dock_move`, `dock_detach`, `dock_redock`, `dock_select` and `dock_close_pane` do by code what the mouse does, `dock_move` on a closed pane opening it beside the target, and `dock_remove_pane` forgets a pane whose code is gone. A change of structure builds the panes of the affected windows again, while choosing a tab builds only its group, so a pane should keep its state in the app's signals rather than its widgets. Tests drive a dock with `send_mouse_move`, `send_mouse_down` and `send_mouse_up` and read `dock_save` or node rectangles (`tests/dock.jai`). `dock_panels(dock)` draws each group as a rounded panel with a gap around them (`Theme.panel_radius` and `panel_gap`), `dock_surface(dock, id, surface)` picks a pane's panel colour (`Theme.sidebar`, `editor_surface` or `panel`) with a one-pixel outline in `Theme.panel_outline`, and without `dock_panels` the dock is flat, as the engine editor's is. `dock_hide_header(dock, id)` shows a pane without a tab header when it's alone in its group.

## Split trees

A `Dock` keeps the size of side panes, but for panes that are peers, such as the editor groups of a code editor, there's `Split_Tree`: leaves with ids you choose and splits that give the first side a share of the room.

```jai
#import "Basic";
#import "Extensions/UI";

main :: () {
    tree := split_tree(0);
    split_leaf(*tree, 0, .RIGHT, 1);  // 0 | 1
    split_leaf(*tree, 1, .BOTTOM, 2); // 0 | (1 over 2)
    print("%\n", split_tree_save(*tree));

    left := split_remove(*tree, 1);   // 0 | 2, and 2 has 1's room
    print("% %\n", left, split_tree_save(*tree));
}
```

```text
{"axis":"horizontal","ratio":0.5,"first":{"leaf":0},"second":{"axis":"vertical","ratio":0.5,"first":{"leaf":1},"second":{"leaf":2}}}
2 {"axis":"horizontal","ratio":0.5,"first":{"leaf":0},"second":{"leaf":2}}
```

`split_view(tree, app, build)` shows the tree in the open container with a divider between the sides of each split. Splits keep their shares when the window changes size, and dragging a divider changes a share, down to 80 points for the smaller side. `split_leaf` and `split_remove` change the shape and build the leaves again, so keep a leaf's state in the app's signals; `split_remove` gives the removed leaf's room to its neighbour and returns it, and the last leaf stays. `split_tree_save` and `split_tree_load` keep shape and shares as JSON, and bad text changes nothing. A drop target with `mark = .ZONES` marks the half of the target that a payload would take, or all of it in the middle, and `drop_zone(info)` names the zone a drop landed in, as the dock does.

## Popups and menus

A popup is a tree of its own on a layer above the main one. `popup(ui, anchor, data, build, options)` opens it at a rectangle or point, with `Popup_Options.placement` `.BELOW`, `.AT_POINT`, `.RIGHT_OF` or `.FILL`, flips it to the other side if it wouldn't fit and keeps it inside the window. It gets input first, a click outside or Escape closes it, `close_popup(handle)` does so by code, an already closed handle is safe to use and a handler may close its own popup.

`open_menu(ui, items, anchor)` and `context_menu(ui, items)` (at the pointer) show `Menu_Entry` lists, with `label`, `shortcut`, `icon`, `enabled`, `checked`, `separator` (`menu_separator()`), `on_select` and `submenu`; Up, Down, Home, End, Enter, Left and Right work and a submenu opens on hover. `menu_bar(menus)` is a row of `Menu_Bar_Menu` titles that switches to the hovered one while a menu is open, `dropdown(choices, selected)` is a combo box over a `Signal(int)`, and `tooltip(node, text)` appears after the pointer rests for `TOOLTIP_DELAY_SECONDS` of the UI's clock, breaking at newlines and wrapping at spaces past `TOOLTIP_MAX_WIDTH`.

`caret_popup(ui, edit, data, build)` opens a popup at `Text_Edit.caret_rect`, where the caret was last painted, below it or above when there's no room, for hover text or completions; it stays where it opened, so close it when the caret moves. `text_offset_at(ui, node, x, y)` gives the byte under a point of a `text_editor` and whether the point is over text, and `text_range_rect(ui, node, start, end)` says where a range is drawn, and together they find the word under the pointer and anchor a hover popup to it.

## Empty states

A pane with nothing to show should say so with a small title and things to do, rather than a large icon over a title over a muted subtitle. `empty_state(title, actions, options)` draws the title, with an optional small `Empty_State_Options.icon`, above a row for each `Empty_Action` of icon, label and shortcut (which is only text, so build it with the platform's modifier name). Rows rest in the muted colour and come forward to the text colour with a soft background under the pointer or the keyboard, run `on_select` on a click, and take Up, Down, Home, End, Enter and Space; `Empty_State_Options.focus` gives the first row the keyboard when nothing else has it. A pane with nothing useful to do uses `empty_note(text)`, a single muted line.

```jai fragment
empty_state("No file open", .[.{ label = "Open File…", icon = .FILE, shortcut = "Ctrl+O", on_select = open_file }], .{ icon = .FILE });
empty_note("No messages");
```

## Tree view, tab strip and terminal

`tree_view(model)` shows something like a file tree, with icons (`Tree_Item.icon`, and `open_icon` for an expanded row), chevrons, indentation, selection and only the rows in view. Your program describes the tree with a `Tree_Model` of procedures (`count`, `item`, `selected`, `expanded` and optionally `activate`, `context` and `decorate`), is told by `key` which row was clicked, on the chevron or with the right button, and can give a row a drop target in `decorate`. `tab_strip(model)` does the same for document tabs with a `Tab_Strip_Model` (`count`, `item`, `active`, `dirty`, `select`, `close`, `context`, `drop`), drawing icons, close buttons and the unsaved dot. With `drop` set tabs can be dragged: a line shows between which two a tab would go (before the one under the pointer's left half, after it for the right), the whole strip is tinted for the end, and `drop(data, from, key, before)` receives the source strip's `data`, the key and the key to go in front of (0 for last). Strips with `drop` take each other's tabs, and your program moves the document.

`terminal_view(session, options)` shows an [`Extensions/Terminal`](terminal.md) session: it polls the shell from a timer, follows its size, paints cells in the monospace font and sends keys, text, paste and the wheel to the shell. The default colours are the theme's background and foreground and its sixteen `ansi_` roles. `Terminal_Options` sets the font size, whether it takes focus and a handler for the shell's end, and `terminal_version` is a signal for what follows the screen, such as its title.

## Suggestions and the command palette

`suggest_list(ui, anchor, items, options)` opens the completion popup a code editor shows while you type. Each `Suggest_Item` has a `label`, a `detail` (a type or signature, muted on the right and cut to fit), a `kind`, optional `filter_text` and `sort_text`, and an `id` that callbacks get back. `Suggest_Kind` uses the language server protocol's completion numbers, so `cast(Suggest_Kind) 3` is a function, and `suggest_icon` and `suggest_color` give each kind its icon and code colour. There's no text field: typing continues in the text underneath and you narrow the list with `suggest_query(list, word)`, which keeps items whose `filter_text` or label contains the letters in order and draws the matches in the accent colour. The list keeps the order it was given, or sorts by `sort_text` when all have one. Up, Down, Page Up and Page Down move, Enter, Tab or a click calls `on_accept` with the id, Escape closes and the wheel scrolls. `docs` builds a panel beside the highlighted item (`suggest_docs`), to the right, else left, else below, shown and hidden with Ctrl or Cmd and Space. `suggest_replace`, `suggest_move`, `suggest_selected`, `suggest_toggle_docs` and `suggest_refresh_docs` act on the handle. Its popup sets `Popup_Options.keeps_focus` and `click_through`, so a press in it leaves the keyboard focus alone and a click outside closes it and still reaches what is beneath.

`command_palette(ui, commands, options)` opens a field over a list of `Palette_Command` (`label`, `shortcut`, `icon`, `on_run`, `on_preview`). Typing keeps the commands whose label has the letters in order (`palette_match`), the list scrolls and keeps the highlight in view, Enter or a click runs a command after closing the palette, and Escape or a click outside closes it. `on_preview` runs as the arrows or typing highlight a command, so something like a colour theme can show itself, and the close handler, which runs before the chosen command, puts it back. `Palette_Options` sets the prompt, the number of lines, the line highlighted on opening (`selected`, which doesn't preview) and the close handler.

## Icons, shapes and drag and drop

`Icon` is a set of vector icons for tools, entity and component kinds, file types, actions and console levels, drawn as strokes and polygons so they're crisp at any scale. `icon(kind, .{ size, color, muted })` is a widget, `draw_icon(ui, kind, rect, color)` draws one from a `paint` procedure, and `Button_Options.icon`, `Tab_Options.icon`, `List_Item_Options.icon` and `Menu_Entry.icon` accept one. `file_icon(name, directory, open)` picks by extension and `icon_tint(kind)` gives its colour. A tree row takes `List_Item_Options.disclosure` for a chevron, changed later by `set_disclosure` and `set_item_icon`. A new icon is an `Icon` value and a case in `paint_icon` (`icons.jai`).

`shapes.jai` adds anti-aliased `draw_line`, `draw_polyline`, `draw_triangle`, `draw_polygon` (convex), `draw_circle`, `draw_circle_outline`, `draw_ellipse`, `draw_arc`, `draw_rect_gradient` and `draw_shadow` (a soft one), which work in a `paint` procedure and look the same on the GPU and in the headless display list.

`drag_source(node, kind, label, id, data)` lets a node start a drag once the pointer has moved a few points, and a plain click still clicks. `drop_target(node, accepts, on_drop, on_hover, can_drop, mark)` takes drops of that `kind` (`""` takes any) and is highlighted during a matching drag, with `mark` choosing `WHOLE`, a line at the nearest edge (`INSERTION`) or the half under the pointer (`HALF`). A target of another kind, or one whose `can_drop` says no, is outlined in the error colour (`drop_refused_under_pointer`) and a release does nothing. `update_drag_source` changes what a source carries, a ghost with the label follows the pointer, Escape cancels and `dragging(ui)` returns the payload. Dock tab dragging is separate.

## Style and motion

`Node_Style` has `gradient` (the end colour, top to bottom or angled), `shadow`, `highlight` (an inner top line), `outline` with `outline_width` and `outline_offset` (a focus ring) and `opacity` (0 is opaque, and children inherit it). Buttons, tabs, checkboxes, list items and text fields ease hover, press and focus over `ui.transition_seconds`, a node opts in with `animated`, and `animating(ui)` says whether anything is still moving, with `needs_frame` true until it settles, so an idle UI draws nothing. A headless UI has no transitions unless `Headless_Options.animate` is set; tests then advance `ui.now` and read `Interaction.hover_t`, `press_t` and `focus_t`. The focus ring shows for keyboard focus only.

A label too wide for its cell ends in "…" (`Text_Options.no_elide` turns that off, and `fit_text` does it by hand), and `Text_Options.wrap_width` makes it a paragraph that wraps at spaces and newlines, while short text keeps the width it needs. `Theme.popup_width` is the width for popups of text, `vertical_separator(height)` is a rule for toolbars and `slider(value, options)` a drag-and-keyboard slider over a `Signal(float)`. `scroll` containers, `virtual_list` and the text editor share one thin scrollbar (`scrollbar.jai`), which fades in while the view moves or the pointer is on it, and a faded bar leaves the app idle. Text in a label, tab, menu item, button or row is centred by the middle of its letters, halfway between capital and lowercase height (`optical_shift`), whatever the font's ascent, descent and line gap, so it lines up with an icon or highlight of the same height.

## Themes

Every colour, spacing (padding, gap, radius, divider and control sizes) and font size comes from `Theme`, and `set_theme(ui, theme)` repaints all windows. `default_theme(mode)` offers `.DARK`, `.LIGHT`, `.MIDNIGHT` and `.HIGH_CONTRAST`; dark and light use a few steps of elevation (`background`, `surface`, `surface_raised`, `surface_overlay`), a blue accent and soft `outline`, `outline_strong`, `shadow` and `highlight`, with `radius_small`, `radius` and `radius_large` for corners. `scaled_theme(theme, factor)` multiplies every length and keeps the colours, and `editor_theme(mode)` is the built-in one scaled by `EDITOR_THEME_SCALE` (1.1), which the engine editor and text editor use.

Colours are named by role and a theme sets all of them: the controls' colours, the surfaces `sidebar`, `editor_surface`, `panel` and `info`, the sixteen terminal colours (`ansi_black` to `ansi_bright_white`) and the code colours (`syntax_keyword`, `syntax_type`, `syntax_function`, `syntax_variable`, `syntax_constant`, `syntax_number`, `syntax_string`, `syntax_comment`, `syntax_directive`, `syntax_operator`, `syntax_punctuation`). `panel_radius` (10) and `panel_gap` (3) size docked panels and `panel_outline` is their border. The bundled themes give the window, title and status bars and editor one colour (the darkest, in a dark theme) with the sidebar and panels a step lighter. A role a palette leaves unset follows the one it derives from (`sidebar` follows `surface`, `ansi_red` follows `error`). `syntax_color(theme, role)` reads a code colour by `Syntax_Role`, and the roles a language server distinguishes (`syntax_property`, `syntax_parameter`, `syntax_macro`, `syntax_namespace`, `syntax_type_parameter`, `syntax_enum_member`, `syntax_decorator`, `syntax_format_specifier`) have colours of their own, which `syntax_role(token_type, modifiers)` reaches from a semantic token's legend name and `Semantic_Modifiers`.

Nine themes are bundled: Jacket Dark and Jacket Light, Catppuccin Mocha and Latte, Dracula, Nord, Gruvbox Dark, Tokyo Night, One Dark, Solarized Dark and Solarized Light. `bundled_themes()` lists them with a stable `id` to save and a `name` to show, and `bundled_theme(id, base)` returns one with the sizes of `base` (the editors' theme by default). Apart from the two Jacket themes, each is a file in `stdlib/Extensions/UI/themes/` with the upstream licence beside it, written by `tools/generators/gen_themes.py` from the palettes pinned in `tools/test-data.toml`, so change a mapping there and rerun it rather than editing a file. `theme_to_json(theme)` and `theme_from_json(text, base)` read and write theme files, with colours as `"#RRGGBB"` or `"#RRGGBBAA"` and numeric sizes, and a field the text leaves out keeps its value from `base`.

Text has three sizes and two weights, so a screen reads in levels instead of one grey:

| Role | Size | Use |
| --- | --- | --- |
| Caption | `caption_size` (11) | shortcut chips, section labels in a hover popup |
| Body | `font_size` (13) | labels, file names, menus, tab titles |
| Title | `title_size` (15), semibold | pane headers, the project name over a file tree |

`small_size()` is one point under body text, and `caption_size()` and `title_size()` read the theme's. `Text_Options.weight` is `.REGULAR` or `.SEMIBOLD` (see [Font](font.md) for how a face is found). Text colours run from `text_strong` (titles and what is current: the open tab, a selected row, error counts) through `text` and `text_secondary` (closed tabs, status text) to `text_muted` (hints, line numbers), picked with `Text_Options.strong`, `secondary`, `muted` and `accent`, and `shortcut_chip(text)` draws a keycap. The accent marks what is current or primary: the open tab's top rule (`Node_Style.highlight_width` sets its thickness), the `accent_soft` wash behind a selected row, the highlighted line in a palette or menu, matched letters, empty-state icons and the status bar's language. Folders in a tree are semibold, files regular, and `file_tint(name)` colours a file's icon by type. Every bundled theme sets `text_strong`, `text_secondary` and `accent_soft`, which `gen_themes.py` mixes from each palette.

## Extending it

A new widget calls `widget(kind, role, style)`, or `begin_container` and `end_container`, and sets what it needs on the node (`pointer`, `focusable`, `text`, `paint`, `on_click`, `on_input`). A `paint` procedure takes `(ui, node)` and finds its own data in `node.paint_data`. The `paint` and `measure` procedures of a `.LEAF` node are tracked, so a signal they `get` repaints or re-measures that node alone. Style defaults live in `Theme` (`theme.jai`), layout in `layout.jai`, text in `text.jai`, editing in `text_edit.jai` and rendering in `render.jai`. A new draw primitive is a `Draw_Kind`, a case in `encode` and the shader in `render.jai`. A focusable widget that ends layout with zero size is warned about once, by role and label, which `#import "Extensions/UI"(DEBUG_WARNINGS = false)` turns off. Changes to text layout must keep width, byte offsets, hit testing and drawing in step, and be tested with a real font, since the synthetic metrics have no kerning.

A few things catch people out. A widget's own rectangle is final only after the frame that laid it out. A `for_expansion` container inside a `for` whose variable is `it` needs a different name. A string a node keeps must outlive the frame that set it, though `set_text` copies. And `get` tracks only inside a binding, a memo, an effect or a leaf's `paint` or `measure`, so a `get` in `build` reads once and tracks nothing.
