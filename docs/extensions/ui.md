# UI

`Extensions/UI` is a native user interface library. It provides a window, its own rendering on [WebGPU](webgpu.md), FreeType text, input routing, layout and a retained widget tree. Widgets are built once, and signals drive what changes. It is native only. [`examples/editor`](../../examples/editor/README.md) is a full application built on it. The model is written up in [ui-reactive](ui-reactive.md).

```jai
#import "Basic";
#import "Extensions/UI";

Counter :: struct { count: *Signal(int); }

main :: () {
    app: Counter;
    run_app(.{title = "Counter", width = 320, height = 200}, *app, build);
}

build :: (app: *Counter) {
    app.count = signal(0);
    for column(.{gap = 8, padding = 16}) {
        label(app, (app: *Counter) -> string { return tprint("Clicked % times", get(app.count)); });
        button("Click me", .{on_click = handler(app, (app: *Counter) { set(app.count, peek(app.count) + 1); })});
    }
}
```

The module needs the wgpu-native library in `native-libs`. The options types are `App_Options` (`title`, `width`, `height`, `theme`, `fonts`, `frame_limit`, `menus`), `Headless_Options` and `Theme`. To screenshot the gallery locally, run `jaic examples/ui-gallery/main.jai -interp -- --screenshot out.png`.

## Signals and frames

`mount(ui, app, build)` runs `build` once. After that `frame(ui)` runs queued input, due timers and changed effects, then lays out and paints only what changed. It returns whether the display list changed. `run_app` runs a frame only when `needs_frame` says so (input, a due timer, a changed signal or a resize), so an idle window sleeps.

- **Signals.** `signal(value)` makes a value, `get` reads it and tracks the reader, `peek` reads without tracking and `set` writes. `memo` caches a derived value and recomputes it once per change. `effect` runs code again when what it read changes. A cycle, a write inside a memo or an effect that never settles is reported as a `Reactive_Error` (`errors`) and stops.
- **Owners.** Everything a build creates belongs to the current owner and is freed with it, newest first. Removing a widget frees its signals, effects and timers.
- **Dynamic text and style.** `label(data, proc)` makes a text node that rebuilds its text when a signal the proc read changes. `bind(node, data, proc)` does the same for any property, such as the text of a button.
- **Dynamic structure.** `show(data, when, when_true, when_false)` builds a branch while a condition holds. `each(...)` builds one row per key, keeps a row's nodes when the list reorders and frees them when it leaves. `virtual_list(...)` is `each` for long lists: it is its own scroll container and builds only the rows in view.
- **Containers are `for` blocks.** `for row(.{gap = 8}) { ... }` is a `for_expansion` on the value `row` returns. The body runs once, in the caller's scope.
- **Events are handlers.** `handler(data, proc)` pairs a proc with its data. Widgets take them as options: `on_click`, `on_change`, `on_submit`. `node.on_input` gets raw events and `ui.on_key` sees every key first, for shortcuts. There are no return values to poll.
- **Layout.** Layout measures bottom up and arranges top down. Rows and columns share leftover space by `grow` and place children with `align` and `justify`. `scroll` containers clip. Sizes are in points. A change that leaves a node's natural size alone stops at that node, and a node whose rectangle did not move is not arranged again.
- **Paint.** Each node keeps its own draw commands. A node is recorded again only when something it read changed, and the display list is assembled from the stored commands.
- **Input.** `send_mouse_*`, `send_scroll`, `send_wheel`, `send_key` and `send_text` queue events. A trackpad's points (`send_scroll`) move content by as many points on screen; a mouse wheel notch (`send_wheel`) scrolls three lines of the widget under the pointer (`Node.line_height`). Hit testing uses the previous layout's rectangles. Focus follows clicks to the nearest `focusable` node. `interaction_of(node)` is a signal of hovered, pressed and focused.
- **Theme.** `theme()` is a tracked read, so a node that reads it repaints on `set_theme` and nothing else does.
- **Timers.** `after(seconds, handler)` runs once, and is cancelled when its owner is freed. `next_wake` tells `run_app` how long it may sleep.
- **Metadata.** Every node keeps its role, label and value for tests and a future accessibility export.

## Text

Text comes from [Font](font.md): `ui.text` is a `Text_System`, and a program that calls its procedures imports `Extensions/Font` too.

- `load_system_fonts` picks the platform's fonts. Override them with `JAI_UI_FONT` and `JAI_UI_MONO_FONT`. If no sans or no monospace font exists, it adds nothing and returns an error text; `run_app` then returns false with that text and `headless` with `system_fonts` stops.
- `headless` uses synthetic fixed metrics, so layout tests need no font file.
- Kerning applies in measuring, drawing, selection and hit testing alike.

`Text_Edit` wraps a [`Text_Buffer`](text-buffer.md) with a caret, an anchor and a scroll position. `handle_key` maps keys to it. `text_editor` is the multi-line widget, with line numbers and `Editor_Options.highlight`; `set_marks(edit, marks)` sets its squiggles. `text_editor` has a vertical scrollbar, and a horizontal one when a line overflows: the thumb is the visible share, fades in when the view moves or the pointer is on the bar, can be dragged, and pages the view when its track is pressed. Diagnostic marks (`underline`) leave a tick on the vertical bar at their lines, even when the thumb has faded. `text_field` is the single-line one. Left and right arrows move the caret as the line shows it (`move_visually`), so in right-to-left text left goes forward; up and down keep the caret's place on screen; a highlighted line is shaped whole; and a selection across a change of direction is drawn in pieces; word and line moves follow the text's order. Both repaint when the `Text_Edit` changes, and one `Text_Edit` shows in one widget at a time. To show one text in several widgets, make a second `Text_Edit` and call `share_text(view, owner)`: the views share the text, its undo history and its version, each keeps its own caret, selection, marks and scroll position, and a caret moves with the text when another view edits. Free the views before the owner.

## Native menus and IME

These work with [Desktop](desktop.md).

- `App_Options.menus` installs a native menu. A pick arrives as the item's shortcut key, or as a `COMMAND` event carrying `action` when the item has no shortcut. `send_menu_action` does the same in tests.
- Composition arrives as `COMPOSITION` events (`send_composition`). `Text_Edit` shows marked text over the caret without touching the buffer. Dirty state and undo change only on commit, which replaces the selection as one undo step. Cancel or focus loss drops the marked text.
- The focused widget sets `ui.ime_active` and `ui.ime_rect` for the candidate window.

## Testing without a window

Testing a build procedure needs no window or GPU:

```jai
ui := headless(.{width = 320, height = 200});
defer free(*ui);

mount(*ui, *app, build);
frame(*ui);
click(*ui, find_label(*ui, "Click me"));
frame(*ui);
expect_equal(find_role(*ui, .TEXT).text, "Clicked 1 times");
expect_snapshot(t, layout_dump(*ui));   // the tree with roles, text and rectangles
```

`ui.stats` counts what a frame did: `computations`, `nodes_created`, `nodes_destroyed`, `nodes_measured`, `nodes_arranged`, `nodes_painted` and `frames_drawn`. `reset_stats` zeroes them, so a test can assert that a change redid only what it should and an idle frame redid nothing. They are counts of nodes and computations, not timings.

Run the module's own tests with `jacket test --path stdlib/Extensions/UI`. They use synthetic fonts and no GPU.

## Keyboard focus

Tab moves the focus to the next focusable widget and Shift+Tab to the one before, scrolling it into view. An open popup keeps it among its own widgets. A text editor, and a custom widget with `on_input` such as a terminal, keep Tab for themselves.

## Widget report

With `JAI_UI_REPORT` naming a file, a UI program writes there what can be clicked and focused each time it settles after a change (and every few frames while it keeps changing); `tools/gui_smoke` reads it. The file is replaced whole. It is JSON, version 1:

- `version`, and `events`: the input events applied since the start.
- `windows`: each with `handle` (the system window), `width` and `height` in pixels, `focus` (a widget id or `""`) and `widgets`.
- A widget has `id` (roles and labels from the window down), `kind` (its `Node_Role`), `label`, `rect` as `[x, y, width, height]` and `point`, where a click reaches it (`[-1, -1]` when nowhere), both in window pixels.
- `state` is `visible`, `clipped` or `covered`; `flags` holds any of `press`, `focus`, `text`, `scroll`, `context`, `disabled`, `close`, `minimize` and `maximize`.

## Rendering and images

The renderer builds a display list (`draw.jai`) of rectangles, glyph quads and clips, with one instance per entry and one draw per clip. A single WGSL pipeline draws rounded rectangles as signed distances and samples the atlas for glyphs. Glyph coverage is adjusted by the text colour before it blends, so light text on a dark background keeps the weight it has in linear light; a target that encodes on write (an sRGB surface) already blends that way and is left alone. `render_to_image` and `write_screenshot` draw offscreen.

`draw_image(ui, rect, image)` stretches borrowed straight-alpha RGBA8 pixels into a rectangle. Keep the pixels alive until presentation or offscreen readback completes.

- `draw_image` uses nearest filtering and clamp-to-edge sampling.
- Destinations and clips are in logical points, multiplied by `ui.text.scale`; scissors floor the start and ceil the end.
- Uploaded images and offscreen targets are `RGBA8Unorm` with no sRGB conversion.
- Colours are `Color` from [Color](color.md): linear light, straight alpha. `rgb(r, g, b, a)` decodes sRGB bytes; for a hex code, `#import "Extensions/Color"` and write `to_linear(hex(0xRRGGBBAA))`. The renderer encodes colours to sRGB for a target that is not `*_SRGB` (windows and offscreen targets) and passes them through for one that is, so gradients and blending happen on the encoded values as before.
- The shader premultiplies straight-alpha source colors and blends source-over. Readback RGB is premultiplied over a transparent-black clear, and alpha stays opaque over an opaque clear.
- `Rendered_Image.pixels` holds packed RGBA rows from top to bottom. Release it with `array_free`.

`create_offscreen_renderer(width, height, adapter_options = null, gpu = null)` takes optional `WGPURequestAdapterOptions`, for example `forceFallbackAdapter`; null uses default selection. A setup failure returns null.

### Testing image rendering

```sh
python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter
```

This runs the real upload, shader, blending and readback in interpreted and compiled modes. It needs the native FreeType and wgpu-native libraries. Only a missing adapter exits 77; device and setup failures fail the test.

`--test ui-gpu` runs `tests/driven/gpu.jai` the same way: the texture pane, shapes, gradients and shadows drawn offscreen, bind-group caching and one GPU shared by two renderers. The module tests in `tests/` call no renderer, so they link without wgpu-native; a test that draws on a GPU goes in `tests/driven/`.

Extend `tests/driven/images.jai` when changing rendering semantics, and keep borrowed-buffer and argument checks in `tests/images.jai`. The `images-ui-intel` CI job runs these checks on macOS x64 (CI job selection).

## GPU panes

`Gpu` is one WebGPU instance, adapter, device and queue. `create_gpu(window)` makes it, `close(gpu)` shuts it down. Pass it as `App_Options.gpu`, or to `create_window_renderer` and `create_offscreen_renderer`, and the app and the UI share the device, so the app can render into a texture the UI then shows. Without one, `run_app` makes its own.

`gpu_view(view_signal, options)` is a pane that draws a `WGPUTextureView` the app owns. Keep the texture alive while the signal holds its view, and call `refresh_gpu_view(node)` after rendering into it again.

- `options.on_resize` gets the pane's size in physical pixels after each layout that changed it. Resize the render target there.
- `options.on_input` gets pointer and key events in pane-local pixels: move, down, up, wheel, key, text and focus lost. A pressed button keeps sending moves and the release outside the pane, so a drag can leave it. Right and middle buttons count too.
- The renderer keeps one bind group per view and frees it when the view is no longer drawn. `Renderer_Stats` counts them.
- `draw_image` uploads once per pixel pointer and size. Pass a `version` when the pixels change in place; without one the renderer hashes them. `Renderer_Stats.image_uploads` and `image_cache_hits` show what happened.

## Windows

`open_window(ui, options, app, build)` opens another window on the same UI and returns a `Window_Id`; `MAIN_WINDOW` is the first. Each window has its own widgets, size, scale, input, focus and display list, but all share signals, the theme and the GPU. Each gets its own `UI_State`: `window_ui(ui, id)`.

- `close(ui, id)` closes a window at the end of the frame, so a handler may close its own window. Closing the main window ends `run_app`.
- `Window_Options.on_close` runs when the user closes the OS frame. Return false to keep the window, or dock its content elsewhere and return true.
- `run_app` drives every window. Input goes to the window it came from; resizes, moves and scale changes are per window.
- `set_zoom(ui, zoom)` zooms every window, from 0.25 to 4. Layout, text and hit-testing all use the zoomed points: a window lays out `size / zoom` points and `ui.text.scale` is the display's scale times the zoom, so text is rasterized again at the larger size and glyphs are cached per pixel size. `window_scale` stays the display's scale, and `ui_zoom(ui)` reads the zoom. `run_app` converts the system's pointer positions and window sizes, so handlers always see zoomed points.
- `screen_point(ui, x, y)`, `window_at(ui, sx, sy)`, `window_rect` and `place_window` convert between window and screen positions.
- A headless UI opens windows too (no OS window), and `frame_all(ui)` runs them all. Tests use this.

## Window title bar

`App_Options.title_bar = .INTEGRATED` draws the window's top row in the UI, under a transparent title bar on macOS and with no system frame on Windows. Linux keeps the system title bar.

- `ui.title_insets` holds the space the system keeps: `left` for the macOS traffic lights, `right` for the three Windows buttons, `height` for the bar. It is zero for `.SYSTEM`.
- `title_leading_inset()` and `window_controls()` clear and draw those spaces; `title_drag_area()` is empty space that drags the window, and `mark_window_drag(node)` makes a whole row do so.
- A press on a drag area moves the window and a double click maximizes it (zooms it on macOS). Anything clickable in the row stays a button.
- `window_hit_at(ui, x, y)` answers what lies at a point: `CAPTION`, `MINIMIZE`, `MAXIMIZE`, `CLOSE` or `CLIENT`. On Windows the resize edges are added by [Desktop](desktop.md#integrated-title-bar), and the maximize button reports `MAXIMIZE` so Windows 11 shows its snap layouts.

The editor uses it: its menu bar is the title bar.

## Docking

`create_dock(ui)` makes a dock that lives as long as the UI. `dock_pane(dock, id, title, app, build)` registers a pane by a stable id, and `dock_view(dock)` shows the dock once in the main window.

The user drags a tab to reorder it, onto the middle of another group to join it, or onto an edge to split that group; a preview shows where it lands. Dropping outside every window, a double click on a tab or the pop-out button moves the pane into its own window. Dropping a tab on a dock, or closing the window, puts it back.

- `dock_save(dock)` and `dock_load(dock, text)` keep the layout as JSON: splits (axis, which side is flexible, the other side's size), tab groups (pane ids, active tab) and the windows the dock opened. A pane the text does not name is closed. A bad text changes nothing and returns an error message.
- A split keeps the size of one side in points and gives the other side whatever is left, so resizing the window changes only the flexible side. `dock_central(dock, id)` marks the pane (the scene view of an editor) whose side is flexible; without one, the larger side is. The central pane shrinks to 200 points; below that the fixed sides of the splits around it shrink together, each by the same share of what it has above 60 points. Dragging a divider sets the fixed side's size. A saved layout with a plain `ratio` still loads and takes its sizes from the window it first opens in.
- `dock_move`, `dock_detach`, `dock_redock`, `dock_select` and `dock_close_pane` do by code what the mouse does. `dock_remove_pane` forgets a pane whose code is gone.
- A structure change builds the panes of the affected windows again; choosing a tab builds only its group. A pane keeps its state in the app's signals, not in its widgets.

Tests drive a dock with `send_mouse_move`, `send_mouse_down` and `send_mouse_up` on the headless UI and read `dock_save` or the nodes' rectangles (`tests/dock.jai`).

`dock_panels(dock)` draws each group as a rounded panel on the window, with a gap around and between the panels (`Theme.panel_radius` and `panel_gap`), and `dock_surface(dock, id, surface)` picks a pane's panel colour (`Theme.sidebar`, `editor_surface` or `panel`), with a one-pixel outline in `Theme.panel_outline`; without `dock_panels` the dock is flat, as the engine editor's is. `dock_hide_header(dock, id)` shows a pane without its tab header when it is alone in its group, as an editor area shows only its own tabs. `dock_move` on a closed pane opens it beside the target.

## Split trees

A `Dock` keeps the size of its side panes. For panes that are peers, such as the editor groups of a code editor, use a `Split_Tree`: leaves with ids you pick, and splits that give their first side a share of the room.

```jai
tree := split_tree(0);
split_leaf(*tree, 0, .RIGHT, 1);   // 0 | 1
split_leaf(*tree, 1, .BOTTOM, 2);  // 0 | (1 over 2)
split_remove(*tree, 1);            // 0 | 2, and 2 has 1's room

split_view(*tree, app, (app: *App, leaf: int) {
    label(tprint("group %", leaf));
});
```

- `split_view` shows the tree, in the container that is open, with a divider between the sides of each split. Every split keeps its share when the window grows or shrinks; dragging a divider changes the share, down to 80 points for the smaller side. Changing the shape with `split_leaf` or `split_remove` builds the leaves again, so keep what a leaf needs in the app's signals.
- `split_leaf(tree, leaf, zone, new_leaf)` splits a leaf on the side `zone` names (`.LEFT`, `.RIGHT`, `.TOP` or `.BOTTOM`). `split_remove(tree, leaf)` takes a leaf out, gives its room to the leaf beside it and returns that leaf; the last leaf stays.
- `split_tree_save` and `split_tree_load` keep the shape and the shares as JSON. A bad text changes nothing and returns an error message.
- A drop target with `mark = .ZONES` marks the half of the target a payload would take, or the whole of it in the middle. `drop_zone(info)` says which zone a drop is in; the dock uses the same zones.

## Popups and menus

A popup is a node tree on an overlay layer above the main tree. `popup(ui, anchor, data, build, options)` opens one at `anchor` (a rectangle or a point; `Popup_Options.placement` is `.BELOW`, `.AT_POINT`, `.RIGHT_OF` or `.FILL`) and returns a `Popup` handle. It flips to the other side when it would not fit and is clamped to the window. It gets input first: a click outside or Escape closes it, and `close_popup(handle)` does it by code. A handle that is already closed is safe to use. A handler may close its own popup.

- `open_menu(ui, items, anchor)` and `context_menu(ui, items)` (at the pointer) show a list of `Menu_Entry`: `label`, `shortcut`, `icon`, `enabled`, `checked`, `separator` (`menu_separator()`), `on_select` and `submenu`. Up, Down, Home, End, Enter, Left and Right work; a submenu opens on hover.
- `menu_bar(menus)` is a row of `Menu_Bar_Menu` titles. While one is open, hovering another switches to it.
- `dropdown(choices, selected)` is a combo box over a `Signal(int)`.
- `tooltip(node, text)` shows after the pointer rests on the node for `TOOLTIP_DELAY_SECONDS` of the UI's clock. A newline starts a new line, and a line wider than `TOOLTIP_MAX_WIDTH` wraps at spaces. Tests advance `ui.now` instead of sleeping.

## Empty states

A pane with nothing to show says so with a small title and a list of things to do, never a large icon over a title over a muted subtitle. `empty_state(title, actions, options)` draws the title (with an optional small icon, `Empty_State_Options.icon`) above one row for each `Empty_Action`: an icon, a label and the shortcut at the right (`shortcut` is only text; build it with the platform's modifier name). The block is a quiet placeholder, left aligned and centred in the pane: the title, icons, labels and shortcut chips rest in the muted colour, with room between the title and the first row. A row comes forward to the text colour and a soft background under the pointer or when the keyboard moves to it, runs `on_select` when clicked, and take the keyboard: Up, Down, Home and End move, Enter and Space run. With `Empty_State_Options.focus` the first row gets the keyboard when nothing else has it.

A pane with no useful action uses `empty_note(text)`, one muted line:

```jai
empty_state("No file open", .[.{ label = "Open File…", icon = .FILE, shortcut = "Ctrl+O", on_select = open_file }], .{ icon = .FILE });
empty_note("No messages");
```

## Tree view and tab strip

`tree_view(model)` shows a tree such as a file tree: rows with an icon (`Tree_Item.icon`, and `open_icon` for an expanded row), a chevron, indentation, a selected look and only the rows in view built. The program lists the tree through a `Tree_Model` of procedures (`count`, `item`, `selected`, `expanded`, and optional `activate`, `context` and `decorate`); it is told which row (by `key`) was clicked, whether on its chevron, or right-clicked, and `decorate` can add a drop target to each row. `tab_strip(model)` does the same for document tabs with a `Tab_Strip_Model` (`count`, `item`, `active`, `dirty`, `select`, `close`, `context`, `drop`): the tab bar, icons, close buttons and the unsaved dot. With `drop` set, tabs can be dragged: a line marks the place between two tabs a tab would take (in front of the one under the pointer's left half, behind it for the right half), the whole strip is tinted for the end, and `drop(data, from, key, before)` is told which strip the tab came from (its `data`), its key and the key it goes in front of (0 for last). Strips with `drop` take each other's tabs; the program moves the document.

## Terminal

`terminal_view(session, options)` shows an `Extensions/Terminal` session: it polls the shell from a timer, follows its size, paints the cells in the monospace font, and sends keys, text, paste and the wheel to the shell (see [terminal](terminal.md)). It draws in the theme's colours: the default background and foreground are the theme's, and the sixteen ANSI colours are the theme's `ansi_` roles; the cells sit a padding in from the edge. `Terminal_Options` sets the font size, whether it takes focus and a handler for the end of the shell; `terminal_version` is a signal for what follows the screen, such as its title.

## Popups at the caret

`Text_Edit.caret_rect` is where the caret was last painted, in window points. `caret_popup(ui, edit, data, build)` opens a popup there: below the caret, or above it when there is no room below, for hover text or a completion list. It stays where it opened, so close it when the caret moves. `text_offset_at(ui, node, x, y)` gives the byte under a point of a `text_editor` and whether the point is over text, and `text_range_rect(ui, node, start, end)` where a range is drawn: together they find the word under the pointer and anchor a hover popup to it.

## Suggestion list

`suggest_list(ui, anchor, items, options)` opens the popup a code editor shows while you type. Each `Suggest_Item` has a `label`, a `detail` (type or signature, drawn muted at the right and cut to fit), a `kind`, optional `filter_text` and `sort_text`, and an `id` that the callbacks get back. `Suggest_Kind` uses the language server protocol's completion item numbers, so `cast(Suggest_Kind) 3` is a function; `suggest_icon` and `suggest_color` give each kind its icon and a colour from the theme's code roles. There is no text field: typing goes on in the text under the popup, and the program narrows the list with `suggest_query(list, word)`, which keeps the items whose `filter_text` (or label) holds the letters in order and draws the matched letters in the accent colour. The list keeps the order it was given, or orders by `sort_text` when every item has one. Up, Down, Page Up and Page Down move the highlight, Enter, Tab or a click calls `on_accept` with the item's id, Escape closes, and the wheel scrolls. `docs` builds a panel beside the highlighted item (`suggest_docs`); it goes right of the list, left when there is no room, and under it when there is none on either side, and Ctrl or Cmd with Space shows and hides it. `suggest_replace`, `suggest_move`, `suggest_selected`, `suggest_toggle_docs` and `suggest_refresh_docs` act on the handle. The popup sets `Popup_Options.keeps_focus` and `click_through`: a press in it leaves the keyboard focus alone, and a click outside closes it and reaches what is beneath.

## Command palette

`command_palette(ui, commands, options)` opens a field over a list of `Palette_Command` (`label`, `shortcut`, `icon`, `on_run`, `on_preview`). Typing keeps the commands whose label holds the typed letters in order (`palette_match`); every match is in the list, which scrolls, and Up, Down, Page Up and Page Down move the highlight and keep it in view, Enter or a click runs it after the palette closes, and Escape or a click outside closes it. `on_preview` runs when the arrow keys or typing highlight a command, before it is chosen, so a choice such as a colour theme can show itself; the close handler, which runs before the chosen command, puts things back. `Palette_Options` sets the prompt, the number of lines, the line highlighted on opening (`selected`, which does not preview) and the close handler.

A row that has `mark_window_drag` is all title bar except its buttons and menu titles: a drag moves the window and a double click zooms it (as the system's setting says on macOS) or maximizes it. Text in a label, tab, menu item, button or row is centred by the middle of its letters, halfway between capital and lowercase height (`optical_shift`), whatever the font's ascent, descent and line gap, so it lines up with an icon or a highlight of the same height.

## Icons

`Icon` is a set of vector icons: tools, entity and component kinds, file types, actions and console levels. They are strokes and polygons, not images or fonts, so they stay crisp at any scale. `icon(kind, .{size, color, muted})` is a widget, `draw_icon(ui, kind, rect, color)` draws one from a `paint` proc, and `Button_Options.icon`, `Tab_Options.icon`, `List_Item_Options.icon` and `Menu_Entry.icon` take one. `file_icon(name, directory, open)` picks the icon for a file or folder by extension and `icon_tint(kind)` gives the colour the editors use for it. A tree row also takes `List_Item_Options.disclosure` for a chevron; `set_disclosure` and `set_item_icon` change both after the row exists. A new icon is an `Icon` value and a case in `paint_icon` (`icons.jai`).

## Drawing shapes

`shapes.jai` adds anti-aliased `draw_line`, `draw_polyline`, `draw_triangle`, `draw_polygon` (convex), `draw_circle`, `draw_circle_outline`, `draw_ellipse`, `draw_arc`, `draw_rect_gradient` and `draw_shadow` (a soft blurred shadow). They work in a `paint` proc and render the same on the GPU and in the headless display list.

## Drag and drop

`drag_source(node, kind, label, id, data)` lets the node start a drag after the pointer moves a few points; a plain click still clicks. `drop_target(node, accepts, on_drop, on_hover, can_drop, mark)` takes drops of that `kind` (`""` takes any) and is highlighted while a matching drag is over it (`mark` picks `WHOLE`, a line at the nearest edge with `INSERTION`, or the half under the pointer with `HALF`); a target of another kind, or one whose `can_drop` check says no, is outlined in the error colour instead (`drop_refused_under_pointer`) and a release over it does nothing. `update_drag_source` changes what a source carries. A ghost with the label follows the pointer, and Escape cancels. `dragging(ui)` returns the payload while a drag runs. Dock tab dragging is separate and unchanged.

## Style and motion

`Node_Style` has `gradient` (the end colour of a top-to-bottom or angled gradient), `shadow`, `highlight` (an inner top line), `outline` with `outline_width` and `outline_offset` (a focus ring), and `opacity` (0 is opaque; children inherit it). Buttons, tabs, checkboxes, list items and text fields ease hover, press and focus over `ui.transition_seconds` of the UI's clock; a node opts in with `animated`. `animating(ui)` says whether any is still moving, and `needs_frame` stays true until they settle, so an idle UI draws nothing. A headless UI has no transition unless `Headless_Options.animate` is set; tests then advance `ui.now` and read `Interaction.hover_t`, `press_t` and `focus_t`. The focus ring shows for keyboard focus only.

Labels end in "…" when their cell is too narrow (`Text_Options.no_elide` turns it off; `fit_text` does it by hand). `Text_Options.wrap_width` turns a label into a paragraph: the text wraps at spaces and newlines into lines no wider than that, and a short text keeps the width it needs. `Theme.popup_width` is the width to give popups of text. `vertical_separator(height)` is a rule for toolbars. `slider(value, options)` is a drag-and-keyboard slider over a `Signal(float)`. `scroll` containers, `virtual_list`s and the text editor share one scrollbar (`scrollbar.jai`): a thin thumb that fades in while the view moves or the pointer is on the bar, can be dragged, and pages the view when its track is pressed. A faded bar leaves the app idle.

## Theme

Every color, spacing (padding, gap, radius, divider and control sizes) and font size comes from `Theme`. `set_theme(ui, theme)` repaints all windows. `default_theme(mode)` has `.DARK`, `.LIGHT`, `.MIDNIGHT` and `.HIGH_CONTRAST`. The dark and light themes use a few elevation steps (`background`, `surface`, `surface_raised`, `surface_overlay`), a blue accent, and soft `outline`, `outline_strong`, `shadow` and `highlight` colours; `radius_small`, `radius` and `radius_large` set the corners. `scaled_theme(theme, factor)` multiplies every length in a theme and keeps the colours. `editor_theme(mode)` is the built-in theme scaled by `EDITOR_THEME_SCALE` (1.1), which the engine editor and the text editor use; `small_size()` is one point under body text, and `caption_size()` and `title_size()` read the theme's caption and title sizes.

Colours are named by role, and a theme sets every role. Beside the controls' colours it has surface roles (`sidebar`, `editor_surface`, `panel`, `info`), the sixteen terminal colours (`ansi_black` to `ansi_bright_white`) that `terminal_view` draws with, and the code colours `syntax_keyword`, `syntax_type`, `syntax_function`, `syntax_variable`, `syntax_constant`, `syntax_number`, `syntax_string`, `syntax_comment`, `syntax_directive`, `syntax_operator` and `syntax_punctuation`. `panel_radius` (10) and `panel_gap` (3) size docked panels and `panel_outline` is their thin border. The bundled themes make the window, the title and status bars and the editor one colour (the darkest in a dark theme), with the sidebar and the panels one step lighter. A role a palette leaves unset follows the role it derives from (`sidebar` the `surface`, `ansi_red` the `error`). `syntax_color(theme, role)` reads a code colour by `Syntax_Role`. The roles a language server tells apart (`syntax_property`, `syntax_parameter`, `syntax_macro`, `syntax_namespace`, `syntax_type_parameter`, `syntax_enum_member`, `syntax_decorator`, `syntax_format_specifier`) have their own colours, and `syntax_role(token_type, modifiers)` maps a semantic token's legend name and `Semantic_Modifiers` to the role.



Nine themes are bundled: Jacket Dark and Jacket Light, Catppuccin Mocha and Latte, Dracula, Nord, Gruvbox Dark, Tokyo Night, One Dark, Solarized Dark and Solarized Light. `bundled_themes()` lists them with a stable `id` to save and a `name` to show; `bundled_theme(id, base)` returns one with the sizes of `base` (the editors' theme by default) and `set_theme` applies it at once. Apart from the two Jacket themes, each is a theme file in `stdlib/Extensions/UI/themes/` with the upstream license beside it. `tools/generators/gen_themes.py` writes them from the upstream palettes pinned in `tools/test-data.toml`, so change a mapping there and rerun it instead of editing a file.

`theme_to_json(theme)` and `theme_from_json(text, base)` read and write a theme file: colors are `"#RRGGBB"` or `"#RRGGBBAA"`, sizes are numbers, and a field the text leaves out keeps its value in `base`.

### Type scale and emphasis

Text has three sizes and two weights, so a screen reads in levels instead of one grey.

| Role | Size | Use |
| --- | --- | --- |
| Caption | `caption_size` (11) | shortcut chips, section labels in a hover popup |
| Body | `font_size` (13) | labels, file names, menus, tab titles |
| Title | `title_size` (15), semibold | pane headers, the project name over a file tree |

`Text_Options.weight` is `.REGULAR` or `.SEMIBOLD` (see [Font](font.md) for how a face is found). Text colours go from `text_strong` (titles and what is current: the open tab, a selected row, error counts) through `text` (body) and `text_secondary` (tabs that are not open, status text) to `text_muted` (hints, line numbers); `Text_Options` has `strong`, `secondary`, `muted` and `accent` to pick one, and `shortcut_chip(text)` draws a shortcut as a keycap. The accent colour marks what is current or primary: the open tab's top rule (`Node_Style.highlight_width` sets its thickness), the wash `accent_soft` behind a selected row, the highlighted line in a palette or menu, the letters a palette query matched, empty-state icons and the language in the status bar. Folders in a tree are semibold, files regular, and `file_tint(name)` colours a file's icon by its type. Every bundled theme sets `text_strong`, `text_secondary` and `accent_soft`; `gen_themes.py` mixes them from the palette's text, muted and accent colours.

## Changing it

- New widget: call `widget(kind, role, style)`, or `begin_container` and `end_container`. Set what it needs on the node (`pointer`, `focusable`, `text`, `paint`, `on_click`, `on_input`). A `.LEAF` node's `paint` and `measure` procs run under a tracker, so any signal they `get` repaints or re-measures that node alone.
- Node style defaults live in `Theme` (`theme.jai`). Layout is in `layout.jai`, text in `text.jai`, text editing in `text_edit.jai` and rendering in `render.jai`.
- New draw primitive: add a `Draw_Kind`, a case in `encode`, and the shader in `render.jai`.
- A focusable widget that ends layout with zero size is reported once as a warning naming its role and label. `#import "Extensions/UI"(DEBUG_WARNINGS = false)` turns it off.
- Text layout changes must keep width, byte offsets, hit testing and drawing in step. Test them with a real font; synthetic metrics have no kerning.
- Gotchas:
  - A widget's own rectangle is final only after the frame that laid it out.
  - A `for_expansion` container inside a `for` named `it` needs a different loop name.
  - A string a node keeps must outlive the frame that set it. `set_text` copies it.
  - Read signals with `get` only inside a binding, a memo, an effect or a leaf `paint` or `measure`. A `get` in `build` reads once and tracks nothing.
  - The display list is in points, and the renderer multiplies by `ui.text.scale`.
