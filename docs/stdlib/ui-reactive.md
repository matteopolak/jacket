# Reactive UI

`Extensions/UI` is rebuilt around signals. A widget is declared once. After that, only the parts that read a changed signal run again. The old design declared every widget, measured every node and painted every node on every frame.

## Why

The old frame cycle was `build`, then `end_frame`: sweep, layout, paint. A frame with queued input ran `build` twice. These counts come from node visits during one frame, measured on the unchanged module with a headless UI (`400x800` for the counter, `400x4000` for the list):

| Case | Nodes declared | Measured | Arranged | Painted |
| --- | ---: | ---: | ---: | ---: |
| Counter, first frame | 3 | 4 | 3 | 4 |
| Counter, frame with nothing changed | 3 | 4 | 3 | 4 |
| Counter, one click (two builds) | 6 | 8 | 6 | 8 |
| 100 rows, first frame | 101 | 102 | 101 | 102 |
| 100 rows, frame with nothing changed | 101 | 102 | 101 | 102 |
| 100 rows, one row's text changed | 101 | 102 | 101 | 102 |

(`Measured` and `Painted` include the root.) Cost grew with the size of the tree, never with the size of the change. An idle frame cost the same as a busy one.

## The model

Three kinds of reactive value, one kind of scope.

- **`Signal(T)`** holds a value. `get` reads it and subscribes the running computation. `peek` reads without subscribing. `set` stores a new value; setting an equal value does nothing.
- **`Memo(T)`** is a derived value. It runs its procedure on first read, and again only after a signal it read has changed, and only when someone reads it. If it recomputes to an equal value, whatever read it is left alone. Reading a memo twice in one frame computes it once.
- **Effect** (`effect`) runs a procedure, remembers which signals and memos it read, and runs again after any of them changes. It runs once when created, then only when `flush` finds it stale.
- **`Scope`** owns what is created while it is current. Freeing a scope frees everything in it, newest first.

`set` never runs an effect. It marks readers stale, and effects queue up. `flush` runs them, each at most once per round, after the memos they read have settled. `frame` calls `flush` once the input has been handled, so a handler that sets three signals causes one run of each affected effect.

Equality is `==` for numbers, booleans and enums, string comparison for strings, and byte comparison for other types.

### Ownership and allocation

Every reactive value is one heap allocation made with the context allocator. It belongs to the scope that was current when it was created. Disposing the scope frees it, unsubscribes it from everything it read and removes it from every list that mentions it. There is no separate free for a signal, a memo or an effect inside a scope.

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

A node is made once, under the scope that is current when its widget procedure runs. When that scope is disposed the node leaves the tree and is freed. Node ids are a counter; call-site hashing, `key`, per-node `state` and the frame arena are gone.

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
- `each(data, count, key, row)` builds one row per index `0..count(data)-1` and identifies each by `key(data, index)`. `count` and `key` are tracked. When they change, rows whose keys are still present keep their nodes, rows whose keys are gone are disposed and new keys are built. Reordering moves nodes without rebuilding them. `row(data, item)` runs once per key inside the row's own scope. `item.index` is a `*Signal(int)` that follows the row when the list changes.

### Text editors

A `Text_Edit` keeps its own signals, made the first time a widget or a reader watches it and released with the UI or the edit, whichever goes first. Any number of editors may show one `Text_Edit`; each repaints when it changes.

- `caret_of(edit)` is the caret's byte offset.
- `selection_of(edit)` is the selected range; with nothing selected both ends are the caret.
- `has_selection_of(edit)` is whether anything is selected. Moving or extending a selection leaves it alone, so a "Copy" button that reads it does not run again.

A reader whose value did not change is not run again.

### Split, grow and nesting

- `text_field` takes `grow` from its options. The default is 0 (as wide as its minimum); `text_editor` defaults to 1.
- A `split` keeps its first pane no larger than leaves the second its minimum, whenever it is laid out, so shrinking the window shrinks the first pane. The position signal keeps what the user chose, and the pane returns to it when the window grows.
- `push_ui` and `pop_ui` nest, also for the UI that is already current. `set_theme(*ui, theme)` works before or after the first `push_ui`; `run_app` uses it for `App_Options.theme`. `run_app` frees the UI's block when the app ends.

## Input

Events are handlers. A handler is a `Handler`, a procedure plus its data, made by `handler(data, proc)`. It runs while input is processed, and whatever it sets is picked up by the following `flush`.

- `Button_Options.on_click`, `checkbox`'s `on_change`, `list_item`'s and `tab`'s `on_select` replace the returned `if button(...)`. Their selected and active state is a parameter that takes a bool, a `*Signal(bool)` or a `*Memo(bool)`: `list_item(text, selected)`, `tab(text, active)` and `tab(text, active, dirty, options)`. `Tab_Result` is gone.
- `ui.on_key` is a `Key_Handler` that sees every key event before the focused node, for shortcuts and menu commands.
- A node's hovered, pressed and focused state is one `Signal(Interaction)`, read with `interaction_of(node)`. A widget that looks different when hovered reads one inside a `bind`, so hover repaints that widget and nothing else.
- A node with an `on_input` handler receives keys, text, composition and commands while focused, and mouse events while pressed. Text editors use it.
- `after(seconds, handler)` runs a handler once the UI's clock passes the time. It replaces `wake_in`. The caret blink is one timer that sets a signal the editor's paint reads.

## What replaces what

| Before | After |
| --- | --- |
| `frame(ui, app, build)` | `mount(ui, app, build)` once, then `frame(ui)` |
| `run_app(options, app, build)` | the same call; `build` runs once |
| `begin_frame`, `end_frame` | gone; `frame` does it |
| `build` runs every frame (twice with input) | runs once, inside the root scope |
| `if button("x") { ... }` | `button("x", .{ on_click = handler(app, proc) })` |
| `checkbox(*bool, text)` returning changed | `checkbox(signal, text)` over a `*Signal(bool)` |
| `label(tprint(...))` each frame | `label(data, proc)` |
| `key(id)` | `each` with `key` |
| `for x: list { widget }` | `each(...)` |
| `if cond { widget }` | `show(...)` |
| `state(node, T)` | a signal, or `scoped_new(T)` |
| `frame_string`, `frame_allocator` | gone; setters copy what they keep |
| `events_of`, `Node_Events` | `interaction_of(node)` and click handlers |
| `request_frame`, `wake_in` | set a signal, or `after` |
| `ui.wants_frame`, `wake_time` | `needs_frame`, `next_wake` |
| `text_editor(edit, options)` | same name; the `Text_Edit` notifies its editor when it changes. `Editor_Options.marks` is replaced by `set_marks(edit, marks)`, and `on_change` and `on_submit` are handlers |
| `ui.theme` field | `theme()` (a tracked read returning `*Theme`); `set_theme(theme)` inside a UI, or `set_theme(*ui, theme)` from outside, at any time |
| `widget`, `begin_container` | same names, node creation without call sites |
| `Node.paint_data` borrowed for one frame | `scoped_new` data that lives with the node |

## Tests

New tests in `stdlib/Extensions/UI/tests/`:

- `reactive.jai`: signals, memos, effects, scopes, flush rounds, equality cutoff, cycles and leaks, without a window.
- `updates.jai`: a counter app updates one text node; a list update lays out only the changed rows; a frame with no change does no work; a memo shared by two labels computes once; removing widgets frees them.

Every other test, and the examples, move to the new API.

## Limits

- Editors that show one `Text_Edit` share its scroll position, and a `text_field` and a `text_editor` should not share one (the field makes the text single-line).
