# UI

`Extensions/UI` is a native user interface library. It provides a window, its own rendering on [WebGPU](webgpu.md), FreeType text, input routing, layout and a retained widget tree. Widgets are built once, and signals drive what changes. It is native only. [`examples/editor`](../../examples/editor/README.md) is a full application built on it. The model is written up in [ui-reactive](../stdlib/ui-reactive.md).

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
- **Input.** `send_mouse_*`, `send_scroll`, `send_key` and `send_text` queue events. Hit testing uses the previous layout's rectangles. Focus follows clicks to the nearest `focusable` node. `interaction_of(node)` is a signal of hovered, pressed and focused.
- **Theme.** `theme()` is a tracked read, so a node that reads it repaints on `set_theme` and nothing else does.
- **Timers.** `after(seconds, handler)` runs once, and is cancelled when its owner is freed. `next_wake` tells `run_app` how long it may sleep.
- **Metadata.** Every node keeps its role, label and value for tests and a future accessibility export.

## Text

Text uses FreeType glyphs in a 1024x1024 shelf-packed atlas.

- `load_system_fonts` picks the platform's fonts. Override them with `JAI_UI_FONT` and `JAI_UI_MONO_FONT`. If no sans or no monospace font exists, it adds nothing and returns an error text; `run_app` then returns false with that text and `headless` with `system_fonts` stops.
- A font without a face has fixed synthetic metrics, which `headless` uses, so layout tests need no font file.
- The SANS slot applies FreeType pair kerning (`pair_kerning`, cached per pixel size and pair) in measuring, drawing, selection and hit testing. MONO is never kerned.
- There is no shaping or bidirectional text.

`Text_Edit` wraps a [`Text_Buffer`](text-buffer.md) with a caret, an anchor and a scroll position. `handle_key` maps keys to it. `text_editor` is the multi-line widget, with line numbers and `Editor_Options.highlight`; `set_marks(edit, marks)` sets its squiggles. `text_field` is the single-line one. Both repaint when the `Text_Edit` changes, and one `Text_Edit` shows in one widget at a time.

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

## Rendering and images

The renderer builds a display list (`draw.jai`) of rectangles, glyph quads and clips, with one instance per entry and one draw per clip. A single WGSL pipeline draws rounded rectangles as signed distances and samples the atlas for glyphs. `render_to_image` and `write_screenshot` draw offscreen.

`draw_image(ui, rect, image)` stretches borrowed straight-alpha RGBA8 pixels into a rectangle. Keep the pixels alive until presentation or offscreen readback completes.

- `draw_image` uses nearest filtering and clamp-to-edge sampling.
- Destinations and clips are in logical points, multiplied by `ui.text.scale`; scissors floor the start and ceil the end.
- Uploaded images and offscreen targets are `RGBA8Unorm` with no sRGB conversion.
- The shader premultiplies straight-alpha source colors and blends source-over. Readback RGB is premultiplied over a transparent-black clear, and alpha stays opaque over an opaque clear.
- `Rendered_Image.pixels` holds packed RGBA rows from top to bottom. Release it with `array_free`.

`create_offscreen_renderer(width, height, adapter_options = null)` takes optional `WGPURequestAdapterOptions`, for example `forceFallbackAdapter`; null uses default selection. A setup failure returns null.

### Testing image rendering

```sh
PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter
```

This runs the real upload, shader, blending and readback in interpreted and compiled modes. It needs the native FreeType and wgpu-native libraries. Only a missing adapter exits 77; device and setup failures fail the test.

Extend `tests/driven/images.jai` when changing rendering semantics, and keep borrowed-buffer and argument checks in `tests/images.jai`. The `images-ui-intel` CI job runs these checks on macOS x64 ([CI job selection](../tools/ci-job-selection.md)).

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
