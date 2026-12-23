# Reactive UI

[`Extensions/UI`](ui.md) builds each widget once, and after that only the parts that read a changed signal run again, so the cost of a frame follows the size of the change rather than the size of the tree. This page is about how that works, which matters once an app has long lists, derived state or widgets of its own.

## Signals, memos, effects and scopes

A `Signal(T)` holds a value, where `get` reads it and subscribes the running computation, `peek` reads without subscribing and `set` stores a new one, doing nothing if it's equal. A `Memo(T)` is derived from other values: it runs on first read, and again only after something it read has changed and somebody reads it, so reading it twice in a frame computes it once, and a recompute that gives an equal value leaves its readers alone. An `effect` runs a procedure once when it's created, records which signals and memos it read, and runs again after any of them changes. A `Scope` owns whatever is created while it's current, and freeing it frees all of that, newest first.

`set` never runs an effect. It marks the readers stale and queues the effects, and `flush` runs them, each at most once per round and after the memos they read have settled. None of this needs a window:

```jai
#import "Basic";
#import "Extensions/UI";

Cart :: struct {
    price: *Signal(int);
    quantity: *Signal(int);
    total: *Memo(int);
}

main :: () {
    reactive: Reactive;
    push_reactive(*reactive);
    defer pop_reactive();
    defer free(*reactive);

    cart: Cart;
    cart.price = signal(5);
    cart.quantity = signal(2);
    cart.total = memo(*cart, (c: *Cart) -> int { return get(c.price) * get(c.quantity); });

    effect(*cart, (c: *Cart) { print("total is %\n", get(c.total)); });

    set(cart.price, 6);
    set(cart.quantity, 3);
    print("nothing has run yet\n");
    flush();

    set(cart.price, 9);
    set(cart.quantity, 2); // 9 * 2 is what it already was
    flush();
    print("% computations\n", reactive.computations);
}
```

```text
total is 10
nothing has run yet
total is 18
5 computations
```

The last `flush` recomputed the memo, found the same 18 and left the effect alone. In a UI, `frame` calls `flush` once the input has been handled, so a handler that sets three signals causes one run of each affected effect. Equality is `==` for numbers, booleans and enums, string comparison for strings and byte comparison for other types.

A cycle is a bug in the program, so it's reported and then broken instead of looping or hanging. A memo that reads itself, directly or through others, reports `.MEMO_CYCLE` naming the path, returns its last value and adds no subscription. Setting a signal inside a memo reports `.WRITE_IN_MEMO` and drops the write. An effect that keeps making itself stale reports `.EFFECT_LOOP` after 32 runs in one `flush` and isn't queued again until its inputs change. `errors` returns what was reported, `clear_errors` empties the list, and each is logged as a warning unless `Reactive.quiet` is set, as tests do.

## Ownership

Every reactive value is one block from the UI's block pool and belongs to the scope that was current when it was made. Disposing the scope frees it, unsubscribes it from what it read and removes it from every list that mentions it, and `free(signal)`, `free(memo)` and `free(effect)` dispose one value early, after which its readers no longer depend on it.

- `scope()` makes a child of the current scope, `push_scope` and `pop_scope` make it current and `free` disposes it.
- `scoped_new(T)` allocates a zeroed `T` that dies with the current scope, which is how a widget's callback data lives exactly as long as the widget.
- `on_cleanup(data, proc)` runs `proc(data)` when the current scope or effect run is disposed or run again.
- An effect owns what it creates while running, so a nested effect or widget is disposed and made again on every run of its parent.
- A value created with no current scope belongs to the `Reactive`'s root and lasts until `free(*reactive)` or its own `free`.

A UI owns one root scope. `mount` runs the app's build procedure inside it and `free(*ui)` disposes it, taking every node, binding, signal and callback made in the build, which the test runner's leak check covers.

## Nodes and bindings

A node is made once, under whatever scope is current when its widget procedure runs, and leaves the tree when that scope goes. A widget has static properties, set once, and bound ones, set by an effect:

```jai fragment
label("Static text");
label(app, (app: *App) -> string { return tprint("Clicked % times", get(app.count)); });
```

The second creates a text node and an effect around the procedure, which subscribes to `count` and nothing else, so when `count` changes only this node's text is replaced. `bind(node, data, proc)` is the general form: the procedure runs as an effect and may call any node setter, such as `set_text`, `set_style`, `set_background` or `set_visible`. Each setter compares with the current value and marks only what it changed, a new text, padding, gap, size, `grow`, `align` or `justify` invalidating measure, and a new colour, border or radius only paint.

## Structure that changes

Fixed structure is plain code, and structure that depends on signals goes through `show`, `each` and `virtual_list`.

`show(data, condition, when_true, when_false)` builds one of two branches (`then` is a keyword, hence the names). The condition is a memo, so a change that leaves it equal does nothing, and when it flips the old branch's scope is disposed and the other built. A branch is a fragment, a node without a layout of its own, whose children the parent lays out as if they were its own.

`each(data, count, key, row)` builds a row for each index below `count(data)` and tells them apart by `key(data, index)`. Without a `key`, or with `null`, rows are matched by index. `count` and `key` are tracked, and when they change, rows whose keys remain keep their nodes, moved if need be, while the others are disposed and new keys built. `row(data, item)` runs once per key in the row's own scope, and `item.index` is a `*Signal(int)` that follows the row around.

A tab's contents belong in a `show` whose condition is that the tab is the active one, which builds them the first time the tab is shown, disposes them when another is chosen and builds nothing for a tab that's never opened:

```jai fragment
show(app, (app: *App) -> bool { return get(app.active) == 0; }, build_first_tab);
```

What a tab has to keep while hidden goes in signals the app owns rather than in its widgets.

## Long lists

`each` makes a node for every row, however few are on screen. `virtual_list` has the same shape, is its own scroll container and builds only the rows in view, plus `overscan` (3) on either side. Each row gets a scope when it comes into view and loses it when it leaves, so memory and frame cost follow the size of the window rather than the length of the list. It returns the list's node.

```jai
#import "Basic";
#import "Extensions/UI";

Log :: struct { lines: int; }
Page :: struct { log: *Log; list: **Node; }

main :: () {
    log := Log.{ lines = 100_000 };

    ui := headless(.{ width = 200, height = 100 });
    defer free(*ui);
    list: *Node;
    page := Page.{ *log, *list };
    mount(*ui, *page, (page: *Page) {
        page.list.* = virtual_list(page.log, (log: *Log) -> int { return log.lines; },
            (log: *Log, item: *Each_Item) { label(tprint("line %", item.key)); }, .{ row_height = 20 });
    });
    frame(*ui);
    print("% nodes created\n", ui.stats.nodes_created);

    scroll_to_index(list, 50_000);
    frame(*ui);
    print("line 0: %, line 50000: %\n", find_label(*ui, "line 0") != null, find_label(*ui, "line 50000") != null);
}
```

```text
19 nodes created
line 0: false, line 50000: true
```

`count` is tracked, and anything else that should rebuild the rows in view, such as a new sort order, is read there too (`get(version)`). `key` and `row` aren't tracked, so a row follows its data through signals, as in `each`.

`Virtual_Options.row_height` gives every row one height, making the scroll extent exactly `count * row_height`. Without it a row is measured when built, and rows not built yet count as the first row's height (or `estimate_height`), so the extent is an estimate that settles as rows are seen. Heights are remembered by index, and a row above the view that turns out taller or shorter than estimated moves the scroll offset by the difference, so what's in view stays put. `Virtual_Options.style` styles the list, which grows to fill its parent when it has neither `height` nor `grow`, and a row is a column holding what `row` builds, clipped to the fixed height if there is one.

The scroll position is a 32-bit float like every node's. Rows stay exactly placed at any length, but past 16 million points (760,000 rows of 22 points) the position moves in steps of 2 points or more, and a trackpad movement smaller than half a step is lost.

`scroll_to(list, key)` scrolls just far enough to show a key's row and returns whether the key exists. It asks `key` for each row in turn, so it suits a command rather than every frame, while `scroll_to_index` goes straight there. Selection is the app's: keep the selected key in a signal and have each row read `get(selected) == item.key` through a memo, as the editor's file tree does. Keyboard focus follows the key, in that when the focused row scrolls out the list notes the key and which focusable node had it, and gives the focus back when that row returns unless it has gone elsewhere meanwhile.

Rows are built during layout, since that's when the viewport and scroll offset are known, and a frame that scrolls or resizes repeats build, measure and arrange while the new rows move the window, at most six passes. There's no virtual grid.

## Layout and paint

Each node caches its natural size and is measured again if it was invalidated or a child's natural size changed. A changed size makes the parent arrange its children again, and an unchanged one stops there. Arranging is skipped for a node whose rectangle, clip and children are all unchanged, and a node that merely moves, such as a row pushed down by a taller one, is repainted because display commands hold absolute coordinates.

Each node also keeps its own display commands, recording them again when stale and otherwise copying them into the frame's list. A leaf's `measure` and `paint` procedures run with tracking on, so a signal read while painting, such as a caret blink or a selection, repaints that one leaf with no build and no layout. A frame where nothing was recorded produces no new display list and the renderer isn't asked to present.

A frame is then:

```text
frame(ui):
    process_input(ui)     // handlers run and set signals
    run due timers
    flush(ui.reactive)    // stale effects: bindings and dynamic structure
    layout                // invalidated nodes only
    paint                 // invalidated nodes only
```

Input causes no second build. `run_app` sleeps unless `needs_frame(ui)` sees queued input, a stale effect, an invalidated node or a due timer. `ui.stats` counts since `reset_stats` the `computations` (memo and effect runs), `nodes_created`, `nodes_destroyed`, `nodes_measured`, `nodes_arranged`, `nodes_painted` and `frames_drawn`, which tests assert on.

## Input

A `Handler` is a procedure with its data, made by `handler(data, proc)`. It runs while input is processed and the following `flush` picks up whatever it set. `Button_Options.on_click`, `checkbox`'s `on_change` and `list_item`'s and `tab`'s `on_select` handle clicks and changes, and their selected or active state is a parameter taking a bool, a `*Signal(bool)` or a `*Memo(bool)`, as in `list_item(text, selected)` and `tab(text, active, dirty, options)`.

`ui.on_key` is a `Key_Handler` that sees every key event before the focused node, for shortcuts and menu commands. A node with `on_input` receives keys, text, composition and commands while focused and mouse events while pressed, which is what text editors use. Hovered, pressed and focused are one `Signal(Interaction)` per node, read with `interaction_of(node)`, and a widget that looks different under the pointer reads it inside a `bind`, so hovering repaints that widget alone. `after(seconds, handler)` runs a handler once the UI's clock passes the time; the caret blink is such a timer setting a signal that the editor's paint reads.

## Text editors and splits

A `Text_Edit` keeps signals of its own, made the first time something watches it and released with the UI or the edit, whichever goes first. `caret_of(edit)` is the caret's byte offset, `selection_of(edit)` the selected range (both ends at the caret when empty) and `has_selection_of(edit)` whether anything is selected. A reader whose value didn't change isn't run again, so extending a selection doesn't rerun a "Copy" button that only asks whether there is one. Several editors may show one `Text_Edit`, sharing its caret, selection and scroll position.

`text_field` takes `grow` from its options, 0 by default, which makes it as wide as its minimum, while `text_editor` defaults to 1. A field submits on Enter and refuses line breaks by itself and leaves the edit's `single_line` as the app set it, so a field and an editor can show the same edit. A `split` never gives its first pane so much that the second falls below its minimum; the position signal keeps what the user chose, so the pane returns to it when the window grows again. `push_ui` and `pop_ui` nest, even for the current UI, and `set_theme` works before or after the first push.

## What a frame costs

`benchmarks/bench/benches/ui.jai` runs frames on a headless 800 × 600 UI, to be read as the `instr` and `allocs` of `jacket bench`:

```sh
jacket bench --path benchmarks/bench first_frame_ idle_frame_ changed_row_ scroll_page_ resized_ type_into
```

| Bench | One iteration |
| --- | --- |
| `first_frame_each_*`, `first_frame_virtual_*` (100, 10k, 100k rows) | a new UI, the app built, one frame drawn, the UI freed |
| `idle_frame_*` | a frame with nothing to do |
| `changed_row_*` | one row's text replaced, then a frame |
| `scroll_page_each_100k`, `scroll_page_virtual_100k` | the list moved one page from the middle, down and up in turn |
| `resized_each_10k`, `resized_virtual_100k` | the window resized, then a frame |
| `type_into_editor` | a letter typed into a `text_editor` of 10 000 lines and taken back, a frame each |

Nodes, signals, memos, effects, scopes, `scoped_new` values, the arrays they own and node text come from a pool the `Reactive` keeps: blocks up to 2 KB are cut from 64 KB chunks and return to a list per size, so a row disposed and built again makes no heap request. `allocs` counts requests to the heap, and `ui.reactive.pool.served` the blocks the pool handed out.

A string is shaped once per font and size into a run that measuring and drawing share (`text.runs`, up to 32 768 runs of strings up to 256 bytes), dropped when a font is added or removed, the scale changes or the glyph atlas starts over. The display list is kept between frames too, and a node that only changed what it draws is written over its old commands. It's reassembled from every node only when nodes came, went or moved, the window changed size, or a node that clips or draws a different number of commands was repainted. A one-row change in a plain list therefore costs the same at any length, while a scroll or resize costs by the number of nodes, which `virtual_list` bounds.
