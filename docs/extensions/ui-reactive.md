# Reactive UI

[`Extensions/UI`](ui.md) builds each widget once, and after that only the parts that read a changed signal run again, so a frame costs what the change costs rather than what the whole tree does. Read this page when an app has long lists, derived values or widgets of its own.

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

The last `flush` recomputed the memo, found the same 18 and left the effect alone. In a UI, `frame` calls `flush` after handling input, so a handler that sets three signals runs each affected effect once.

Cycles are reported and broken instead of hanging: a memo that reads itself (`.MEMO_CYCLE`), a signal set inside a memo, whose write is dropped (`.WRITE_IN_MEMO`), and an effect that keeps making itself stale (`.EFFECT_LOOP`, after 32 runs in one `flush`). `errors` returns the reports, `clear_errors` empties them, and each is logged unless `Reactive.quiet` is set.

## Ownership

Every reactive value is one block from the UI's block pool and belongs to the scope that was current when it was made. Disposing the scope frees it, unsubscribes it from what it read and removes it from every list that mentions it, and `free(signal)`, `free(memo)` and `free(effect)` dispose one value early, after which its readers no longer depend on it.

- `scope()` makes a child of the current scope, `push_scope` and `pop_scope` make it current and `free` disposes it.
- `scoped_new(T)` allocates a zeroed `T` that dies with the current scope, which is how a widget's callback data lives exactly as long as the widget.
- `on_cleanup(data, proc)` runs `proc(data)` when the current scope or effect run is disposed or run again.
- An effect owns what it creates while running, so a nested effect or widget is disposed and made again on every run of its parent.
- A value created with no current scope belongs to the `Reactive`'s root and lasts until `free(*reactive)` or its own `free`.

A UI owns one root scope. `mount` runs your build procedure inside it, and `free(*ui)` frees every node, signal and callback made there.

## Nodes and bindings

A node is made once, under whatever scope is current when its widget procedure runs, and leaves the tree when that scope goes. A widget has static properties, set once, and bound ones, set by an effect:

```jai fragment
label("Static text");
label(app, (app: *App) -> string { return tprint("Clicked % times", get(app.count)); });
```

The second reads `count`, so only this label's text is replaced when `count` changes. `bind(node, data, proc)` is the general form: `proc` may call any node setter, such as `set_text`, `set_style`, `set_background` or `set_visible`, and runs again when something it read changes. A setter given the current value does nothing.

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

Past about 16 million points of content (760,000 rows of 22 points), scrolling moves in steps of 2 points or more, and a very small trackpad movement is lost. There's no virtual grid.

`scroll_to(list, key)` scrolls just far enough to show a key's row and returns whether the key exists. It asks `key` for each row in turn, so it suits a command rather than every frame, while `scroll_to_index` goes straight there. Selection is the app's: keep the selected key in a signal and have each row read `get(selected) == item.key` through a memo, as the editor's file tree does. Keyboard focus follows the key, in that when the focused row scrolls out the list notes the key and which focusable node had it, and gives the focus back when that row returns unless it has gone elsewhere meanwhile.

## What a frame does

A frame handles the queued input, which is when your handlers set signals, runs due timers, calls `flush`, and then lays out and paints only what was invalidated. A signal read in a leaf's `measure` or `paint` procedure, such as a caret blink, re-measures or repaints that leaf alone. A change that leaves a node's size as it was goes no further, and a frame that changed nothing presents nothing. `run_app` sleeps until `needs_frame(ui)` sees input, a changed signal, an invalidated node or a due timer.

`ui.stats` counts, since `reset_stats`, the `computations`, `nodes_created`, `nodes_destroyed`, `nodes_measured`, `nodes_arranged`, `nodes_painted` and `frames_drawn`, so a test can check that a change did only what it should. A change to one row of a plain list costs the same at any length, while scrolling or resizing costs by the number of nodes, which `virtual_list` bounds.

## Input

A handler runs while input is processed, and the `flush` that follows picks up what it set. `list_item` and `tab` take their selected or active state as a `bool`, `*Signal(bool)` or `*Memo(bool)`. `interaction_of(node)` is a signal of hovered, pressed and focused, so a widget that looks different under the pointer reads it in a `bind` and hovering repaints that widget alone.

A `Text_Edit` has signals too: `caret_of(edit)`, `selection_of(edit)` and `has_selection_of(edit)`. A reader whose value didn't change isn't run again, so extending a selection doesn't rerun a "Copy" button that only asks whether there is one.
