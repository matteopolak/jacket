# Reactive UI

`Extensions/UI` builds each widget once. After that, only the parts that read a changed signal run again, so cost follows the size of a change, not the size of the tree.

## The model

Three kinds of reactive value, one kind of scope.

- **`Signal(T)`** holds a value. `get` reads it and subscribes the running computation. `peek` reads without subscribing. `set` stores a new value; setting an equal value does nothing.
- **`Memo(T)`** is a derived value. It runs its procedure on first read, and again only after a signal it read has changed, and only when someone reads it. If it recomputes to an equal value, whatever read it is left alone. Reading a memo twice in one frame computes it once.
- **Effect** (`effect`) runs a procedure, remembers which signals and memos it read, and runs again after any of them changes. It runs once when created, then only when `flush` finds it stale.
- **`Scope`** owns what is created while it is current. Freeing a scope frees everything in it, newest first.

`set` never runs an effect. It marks readers stale, and effects queue up. `flush` runs them, each at most once per round, after the memos they read have settled. `frame` calls `flush` once the input has been handled, so a handler that sets three signals causes one run of each affected effect.

Equality is `==` for numbers, booleans and enums, string comparison for strings, and byte comparison for other types.

### Ownership and allocation

Every reactive value is one block, made from the UI's block pool. It belongs to the scope that was current when it was created. Disposing the scope frees it, unsubscribes it from everything it read and removes it from every list that mentions it. `free(signal)`, `free(memo)` and `free(effect)` dispose one value before its scope does; whatever read it stops depending on it.

- `scope()` makes a child of the current scope. `free(scope)` frees it early; `push_scope(scope)` and `pop_scope()` make it the current one.
- `scoped_new(T)` allocates a zeroed `T` that dies with the current scope. It is how a widget's callback data lives exactly as long as the widget.
- `on_cleanup(data, proc)` runs `proc(data)` when the current scope or effect run is disposed or re-run.
- An effect owns what it creates while it runs, so a nested effect or widget is disposed and recreated on every re-run of its parent.
- Created with no current scope, a value belongs to the `Reactive`'s root and is freed by `free(*reactive)`, or earlier by `free` on the value.

The UI owns one root scope. `mount` runs the app's build procedure inside it, and `free(*ui)` disposes it. Every node, binding, signal and callback made in the build is gone after that, and the test runner's leak check covers it.

### Cycles

A cycle is a program bug, so it is reported and then broken. It is never left to loop or hang.

- A memo that reads itself, directly or through other memos, reports `.MEMO_CYCLE` naming the memos on the path. The read returns the last value and adds no subscription.
- Setting a signal inside a memo reports `.WRITE_IN_MEMO`. The set is dropped.
- An effect that keeps making itself stale reports `.EFFECT_LOOP` after 32 runs in one `flush` and is not queued again until its inputs change.

`errors` returns them; `clear_errors` empties the list. Each is also logged as a warning unless `quiet` is set on the `Reactive`, which tests do.

## The UI on top of it

A node is made once, under the scope that is current when its widget procedure runs. When that scope is disposed the node leaves the tree and is freed. Node ids are a counter.

A widget has static properties, set once, and bound properties, set by an effect:

```jai
label("Static text");
label(app, (a: *App) -> string { return tprint("Clicked % times", get(a.count)); });
```

`label(data, proc)` creates the text node and an effect that reads the procedure's result. The effect subscribes to `a.count` and to nothing else. When `a.count` changes, only this node's text is replaced. If its width did not change nothing around it is laid out again.

`bind(node, data, proc)` is the general form. The procedure runs as an effect and may call any node setter (`set_text`, `set_style`, `set_background`, `set_visible`, ...). Each setter compares with the current value and marks only what it changed:

- A change to text, padding, gap, size, grow, align or justify invalidates **measure**.
- A change to colour, border or radius invalidates **paint**.

### Layout

Each node caches its natural size. A node needs measuring if it was invalidated or if a child's natural size changed. After measuring, a changed natural size makes the parent re-arrange its children; an unchanged one stops there. Arranging a node whose rectangle, clip and children are all unchanged is skipped. Moving a node, for example a row pushed down by a taller row above it, repaints it, because display commands hold absolute coordinates.

A leaf widget may supply a `measure` procedure. Layout runs it with tracking on, so a signal it reads invalidates that leaf's measure.

### Paint

Each node keeps its own display commands. A node whose commands are stale records them again; clean nodes are copied as they are into the frame's display list. `paint` procedures of leaf widgets run with tracking on, so a signal read while painting (a caret blink, a selection) repaints that one leaf, with no build and no layout.

The frame draws only if something was recorded, so a frame with no change produces no new display list and the renderer is not asked to present.

### Frame

```
frame(ui):
    process_input(ui)     // handlers run; they set signals
    run due timers
    flush(ui.reactive)    // stale effects run: bindings, dynamic regions
    layout (only invalidated nodes)
    paint  (only invalidated nodes)
```

There is no second build after input. `run_app` sleeps unless `needs_frame(ui)`: queued input, a stale effect, an invalidated node or a due timer.

### Counters

`ui.stats` counts, per frame since `reset_stats`: `computations` (memo and effect runs), `nodes_created`, `nodes_destroyed`, `nodes_measured`, `nodes_arranged`, `nodes_painted` and `frames_drawn`. Tests assert on these; they are counts, not timings.

## Dynamic structure

Static structure is plain code. Structure that depends on signals goes through two forms.

- `show(data, condition, when_true, when_false)` builds `when_true` when `condition(data)` is true and `when_false` when false (`then` is a keyword). The condition is a memo, so a change that leaves it equal does nothing, and an effect builds the branch. When it flips, the branch's scope is disposed and the other is built. A branch's contents are one fragment: a node with no layout of its own, which the parent lays out as if its children were its own.
- `each(data, count, key, row)` builds one row per index `0..count(data)-1` and identifies each by `key(data, index)`. `key` is optional: `each(data, count, row)` (or `null` for `key`) matches rows by index, so `item.key` is the index and a row stays for as long as its index is in the list. `count` and `key` are tracked. When they change, rows whose keys are still present keep their nodes, rows whose keys are gone are disposed and new keys are built. Reordering moves nodes without rebuilding them. `row(data, item)` runs once per key inside the row's own scope. `item.index` is a `*Signal(int)` that follows the row when the list changes.

### Long lists

`each` builds a node for every row, however few are on screen. For a list that can be long, use `virtual_list`. It has the same shape as `each` and is its own scroll container.

```jai,ignore
virtual_list(data, count, key, row, .{ row_height = 22 });
virtual_list(data, count, row);          // rows match by index, and are measured as they are built
```

It returns the list's node. Only the rows in view, and `overscan` (3) more on each side, are built. A row is built in a scope of its own when it comes into view and that scope is disposed when it leaves, so memory and frame cost follow the size of the window, not the length of the list. Rows whose key stays in view keep their nodes when the list changes around them, as in `each`.

- `count(data)` is tracked. Anything else that should rebuild the rows in view, such as a new sort order, is read inside `count` (`get(version)`). `key(data, index)` and `row(data, item)` are not tracked. A row follows its data through signals, as in `each`.
- `Virtual_Options.row_height` gives every row one height, and the scroll extent is `count * row_height`. Without it a row is measured when it is built and the rows not built yet count as the first row's height (`estimate_height` sets another), so the extent is an estimate that becomes exact as rows are seen. Heights are remembered by row index. A row above the view that turns out taller or shorter than the estimate moves the scroll offset by the difference, so what is in view stays put.
- `Virtual_Options.style` is the list's own style. With neither `height` nor `grow` set, the list grows to fill its parent.
- A row is a column that holds what `row` builds, as the children of a `scroll` are. In a fixed-height list it is that tall and clips.
- `scroll_to(list, key)` scrolls just far enough to show the row with that key and returns whether the key exists. It asks `key` for each row in turn, so use it for a command, not every frame. `scroll_to_index(list, index)` is the direct form.
- Selection is the app's: keep the selected key in a signal and let each row read `get(selected) == item.key` through a memo, as the editor's file tree does. A row that scrolls away and back reads it again.
- Keyboard focus follows the key. When the row that has focus scrolls out, the list notes the key and which of the row's focusable nodes had it. The row built later for the same key gets focus again, unless the user has focused something else in the meantime. While the row is away, no node has focus.

Rows are built while the window is laid out, because that is when the viewport and scroll offset are known. A frame that scrolls or resizes builds, measures and arranges, and repeats while the rows it built move the window (at most six passes).

The editor's file tree is a `virtual_list`.

Not done: `virtual_grid`. It needs rows of several cells with a column count that depends on the width. It does not fall out of this code, so it stays out.

### Lazy tab contents

A tab's contents belong in a `show` whose condition is that the tab is the active one. They are built the first time the tab is shown and disposed when another tab is chosen. Nothing is built for a tab that was never opened. (`updates.jai` has the test.)

```jai,ignore
show(app, (a: *App) -> bool {
    return get(a.active) == 0;
}, build_first_tab);
```

A tab whose contents must keep their state while hidden keeps that state in signals owned by the app, not in the tab's widgets.

### Text editors

A `Text_Edit` keeps its own signals, made the first time a widget or a reader watches it and released with the UI or the edit, whichever goes first. Any number of editors may show one `Text_Edit`; each repaints when it changes.

- `caret_of(edit)` is the caret's byte offset.
- `selection_of(edit)` is the selected range; with nothing selected both ends are the caret.
- `has_selection_of(edit)` is whether anything is selected. Moving or extending a selection leaves it alone, so a "Copy" button that reads it does not run again.

A reader whose value did not change is not run again.

### Split, grow and nesting

- `text_field` takes `grow` from its options. The default is 0 (as wide as its minimum); `text_editor` defaults to 1. A field submits on Enter and refuses line breaks for itself; the edit's own `single_line` is left as the app set it, so a field and an editor can show one `Text_Edit`.
- A `split` keeps its first pane no larger than leaves the second its minimum, whenever it is laid out, so shrinking the window shrinks the first pane. The position signal keeps what the user chose, and the pane returns to it when the window grows.
- `push_ui` and `pop_ui` nest, also for the UI that is already current. `set_theme(*ui, theme)` works before or after the first `push_ui`; `run_app` uses it for `App_Options.theme`. `run_app` frees the UI's block when the app ends.

## Input

Events are handlers. A handler is a `Handler`, a procedure plus its data, made by `handler(data, proc)`. It runs while input is processed, and whatever it sets is picked up by the following `flush`.

- `Button_Options.on_click`, `checkbox`'s `on_change`, `list_item`'s and `tab`'s `on_select` handle clicks and changes. Their selected and active state is a parameter that takes a bool, a `*Signal(bool)` or a `*Memo(bool)`: `list_item(text, selected)`, `tab(text, active)` and `tab(text, active, dirty, options)`.
- `ui.on_key` is a `Key_Handler` that sees every key event before the focused node, for shortcuts and menu commands.
- A node's hovered, pressed and focused state is one `Signal(Interaction)`, read with `interaction_of(node)`. A widget that looks different when hovered reads one inside a `bind`, so hover repaints that widget and nothing else.
- A node with an `on_input` handler receives keys, text, composition and commands while focused, and mouse events while pressed. Text editors use it.
- `after(seconds, handler)` runs a handler once the UI's clock passes the time. The caret blink is one timer that sets a signal the editor's paint reads.

## Benchmarks

`benchmarks/bench/benches/ui.jai` measures frames on a headless UI (`800x600`). Each bench is one frame, reported as instructions and allocations (`instr` and `allocs` of `jacket bench`), not time.

```sh
jacket bench --path benchmarks/bench first_frame_ idle_frame_ changed_row_ scroll_page_ resized_ type_into
```

| Bench | One iteration |
| --- | --- |
| `first_frame_each_*`, `first_frame_virtual_*` (100, 10k, 100k rows) | a new UI, the app built, one frame drawn, the UI freed |
| `idle_frame_*` | a frame with nothing to do |
| `changed_row_*` | one row's text replaced, then a frame |
| `scroll_page_each_100k`, `scroll_page_virtual_100k` | the list moved one page, alternating down and up, from the middle |
| `resized_each_10k`, `resized_virtual_100k` | the window gets another size, alternating, then a frame |
| `type_into_editor` | a letter typed into a `text_editor` of 10 000 lines, then taken back, a frame each |

Nodes, cells (signals, memos, effects, scopes), what `scoped_new` makes, the arrays they own and a node's text come from a pool kept by the `Reactive`: blocks up to 2 KB come from 64 KB chunks and go back to a list per size when disposed, so a row that is built and disposed again takes no heap request. The `allocs` column counts requests to the heap; the blocks the pool hands out are `ui.reactive.pool.served`.

Text is shaped once per string into a run kept by font, size and text (`text.runs`, up to 32 768, strings up to 256 bytes), and measuring and drawing read the same run. The cache is dropped when a font is added or removed, the scale changes or the glyph atlas starts over.

The display list is kept between frames. A node that only changed what it draws is written over its old commands; the list is put together again from every node only when nodes came, went or moved, the window changed size, or a node that clips or draws a different number of commands was repainted. A one-row change in a plain list therefore costs the same at any length, while a scroll or resize costs by the number of nodes, which `virtual_list` bounds.

## Limits

- Editors that show one `Text_Edit` share its scroll position.
