# UI

`Extensions/UI` is a native user interface library. It provides a window, its own rendering on [WebGPU](webgpu.md), FreeType text, input routing, layout and a retained widget tree. App code declares the widgets with plain calls every frame. It is native only. [`examples/editor`](../../examples/editor/README.md) is a full application built on it.

```jai
#import "Basic";
#import "Extensions/UI";

App :: struct { count: int; }

main :: () {
    app: App;
    run_app(.{title = "Counter", width = 320, height = 200}, *app, build);
}

build :: (app: *App) {
    for column(.{gap = 8, padding = 16}) {
        label(tprint("Clicked % times", app.count));
        if button("Click me") app.count += 1;
    }
}
```

The module needs the wgpu-native library in `native-libs`. The options types are `App_Options` (`title`, `width`, `height`, `theme`, `fonts`, `frame_limit`, `menus`), `Headless_Options` and `Theme`.

To take a local screenshot of the gallery, run `jaic examples/ui-gallery/main.jai -interp -- --screenshot out.png`.

## Frames and widgets

`frame(ui, app, build)` runs `process_input`, `begin_frame`, your `build`, then `end_frame`. `end_frame` sweeps unseen nodes, lays out and paints.

`run_app` runs a frame only when an event, a request (`request_frame`, `wake_in`) or a resize needs one, so an idle window sleeps. A frame with queued input builds twice. The second build sees the input spent, so widgets above the one that reacted do not show stale state.

- **Keys.** A node's id is its call site, its parent and how many times that site ran under the parent this frame. Loops work without keys. Call `key(id)` before a widget in a list whose order changes. Scroll offsets, focus and per-node `state(node, T)` live in the tree by id.
- **Containers are `for` blocks.** `for row(.{gap = 8}) { ... }` is a `for_expansion` on the value `row` returns. The body is plain code in the caller's scope. `split` runs its body twice.
- **Widgets return what happened.** `button` returns whether it was clicked, and `checkbox(*bool)` returns whether it changed. There are no callbacks. The app owns its data, and the library owns widget state.
- **Layout.** Layout measures bottom up and arranges top down. Rows and columns share leftover space by `grow` and place children with `align` and `justify`. `scroll` containers clip. Sizes are points.
- **Input.** `send_mouse_*`, `send_scroll`, `send_key` and `send_text` queue events. Hit testing uses the previous frame's rectangles, so a click reaches a widget one frame after it was drawn. Focus follows clicks to the nearest `focusable` node.
- Roles, labels and values are kept on every node for tests and a future accessibility export.

## Text

Text uses FreeType glyphs in a 1024x1024 shelf-packed atlas.

- `load_system_fonts` picks the platform's fonts. Override them with `JAI_UI_FONT` and `JAI_UI_MONO_FONT`. When no sans or no monospace font exists, it adds nothing and returns an error text. `run_app` then returns false with that text, and `headless` with `system_fonts` stops.
- A font without a face has fixed synthetic metrics. `headless` uses them, so layout tests need no font file.
- The SANS slot applies FreeType pair kerning (`pair_kerning`, cached per pixel size and pair). Measuring, drawing, selection and hit testing all use it. MONO is never kerned.
- There is no shaping or bidirectional text.

`Text_Edit` wraps a [`Text_Buffer`](text-buffer.md) with a caret, an anchor and a scroll position. `handle_key` maps keys to it. `text_editor` is the multi-line widget, with line numbers, `Editor_Options.highlight` and `marks`. `text_field` is the single-line one.

## Native menus and IME

These work with [Desktop](desktop.md).

- `App_Options.menus` installs a native menu. A pick arrives as the item's shortcut key. An item without a shortcut arrives as a `COMMAND` event carrying `action`. `send_menu_action` does the same in tests.
- Composition arrives as `COMPOSITION` events (`send_composition`). `Text_Edit` shows marked text over the caret without touching the buffer. Dirty state and undo change only on commit, which replaces the selection as one undo step. Cancel or focus loss drops the marked text.
- The focused widget sets `ui.ime_active` and `ui.ime_rect` for the candidate window.

## Testing without a window

Testing a build procedure needs no window or GPU:

```jai
ui := headless(.{width = 320, height = 200});
defer free_ui(*ui);

frame(*ui, *app, build);
click(*ui, find_label(*ui, "Click me"));
frame(*ui, *app, build);
expect_equal(app.count, 1);
expect_snapshot(t, layout_dump(*ui));   // the tree with roles, text and rectangles
```

Run the module's own tests with `jacket test --path stdlib/Extensions/UI`. They use synthetic fonts and no GPU.

## Rendering and images

The renderer builds a display list (`draw.jai`) of rectangles, glyph quads and clips. It uses one instance per entry and one draw per clip. A single WGSL pipeline draws rounded rectangles as signed distances and samples the atlas for glyphs. `render_to_image` and `write_screenshot` draw offscreen.

`draw_image(ui, rect, image)` stretches borrowed straight-alpha RGBA8 pixels into a rectangle. Keep the pixels alive until presentation or offscreen readback completes.

- `draw_image` uses nearest filtering and clamp-to-edge sampling.
- Destinations and clips are in logical points, multiplied by `ui.text.scale`. Scissors floor the start and ceil the end.
- Uploaded images and offscreen targets are `RGBA8Unorm` with no sRGB conversion.
- The shader premultiplies straight-alpha source colors and blends source-over. Readback RGB is premultiplied over a transparent-black clear, and alpha stays opaque over an opaque clear.
- `Rendered_Image.pixels` holds packed RGBA rows from top to bottom. Release it with `array_free`.

`create_offscreen_renderer(width, height, adapter_options = null)` takes optional `WGPURequestAdapterOptions`, for example `forceFallbackAdapter`. Null uses default selection. A setup failure returns null.

### Testing image rendering

```sh
PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter
```

This runs the real upload, shader, blending and readback in interpreted and compiled modes. It needs the native FreeType and wgpu-native libraries. Only a missing adapter exits 77. Device and setup failures fail the test.

Extend `tests/driven/images.jai` when changing rendering semantics. Keep borrowed-buffer and argument checks in `tests/images.jai`. The `images-ui-intel` CI job runs these checks on macOS x64 ([CI job selection](../tools/ci-job-selection.md)).

## Changing it

- New widget: call `widget(kind, role, style, loc)`, or `begin_container` and `end_container`, with `#caller_location`. Set what it needs on the node (`pointer`, `focusable`, `text`, `paint`), read `events_of(ui, node)` and return what happened. A `.LEAF` node's `paint_data` must outlive the frame (`frame_allocator(ui)`).
- Style defaults live in `Theme` (`theme.jai`). Layout is in `layout.jai`, text in `text.jai`, text editing in `text_edit.jai` and rendering in `render.jai`.
- New draw primitive: add a `Draw_Kind`, a case in `encode`, and the shader in `render.jai`.
- A focusable widget that ends layout with zero size is reported once as a warning naming its role, label and key. `#import "Extensions/UI"(DEBUG_WARNINGS = false)` turns that off.
- Text layout changes must keep width, byte offsets, hit testing and drawing in step. Test them with a real font, since synthetic metrics have no kerning.
- Gotchas:
  - A widget's own rectangle comes from the previous layout.
  - A `for_expansion` container inside a `for` named `it` needs a different loop name.
  - Strings a node keeps must be copied with `frame_string`.
  - The display list is in points, and the renderer multiplies by `ui.text.scale`.
