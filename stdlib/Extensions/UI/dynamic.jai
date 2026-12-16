// Bindings and the two forms of structure that depends on signals: `show` and `each`.
//
// A binding is an effect. Whatever it reads with `get` it depends on, so only the property it sets
// is updated when a signal changes. `show` and `each` run their branches and rows once, inside
// scopes of their own, and dispose them when the condition flips or the key goes away.

// Run `proc(data, node)` as an effect: it runs now and again whenever a signal or memo it read
// changes. It sets what depends on those signals with the node setters (`set_text`, `set_style`,
// `set_text_style`, ...), which mark only what changed. The effect lives as long as the scope that
// is current now.
//
// - node: the node the procedure updates.
// - data: passed to `proc`. It must outlive the scope: `scoped_new` makes data that does.
// - proc: reads signals and updates `node`.
//
// ```jai
// ui := headless();
// defer free(*ui);
// Page :: struct {
//     title: *Signal(string);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.title = create_signal("Home");
//     node := label("");
//     bind(node, p, (p: *Page, node: *Node) {
//         set_text(node, get(p.title));
//     });
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "Home");
// set(page.title, "About");
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "About");
// ```
bind :: (node: *Node, data: *$D, proc: (*D, *Node)) {
    b := scoped_new(Bind);
    b.node = node;
    b.data = data;
    b.proc = cast((data: *void, node: *Node)) proc;

    create_effect(b, (b: *Bind) {
        b.proc(b.data, b.node);
    });
}

// Bind the node's text to `text(data)`: the node's text and label are replaced when a signal the
// procedure reads changes. `label_with` is a label made with this.
//
// - node: a text node.
// - data: passed to `text`.
// - text: returns the new text. The node copies it.
//
// ```jai
// ui := headless();
// defer free(*ui);
// Page :: struct {
//     n: *Signal(int);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.n = create_signal(1);
//     bind_text(button("Count"), p, (p: *Page) -> string {
//         return tprint("Count %", get(p.n));
//     });
// });
// frame(*ui);
// assert(find_role(*ui, .BUTTON).text == "Count 1");
// ```
bind_text :: (node: *Node, data: *$D, text: (*D) -> string) {
    b := scoped_new(Text_Bind);
    b.node = node;
    b.data = data;
    b.text = cast((data: *void) -> string) text;

    create_effect(b, (b: *Text_Bind) {
        text := b.text(b.data);
        set_text(b.node, text);
        set_label(b.node, text);
    });
}

// Build `when_true` while `condition(data)` is true and `when_false` while it is false. The condition is
// tracked; when its value flips, the branch that was built is disposed (its nodes, signals and
// effects) and the other one is built in its place. The branches themselves are not tracked: what
// they read does not rebuild them.
//
// - data: passed to all three procedures.
// - condition: reads signals and returns which branch is wanted.
// - when_true: builds the widgets for true.
// - when_false: builds the widgets for false, or null for none.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// Page :: struct {
//     signed_in: *Signal(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.signed_in = create_signal(false);
//     show(p, (p: *Page) -> bool {
//         return get(p.signed_in);
//     },
//         (p: *Page) {
//             label("Welcome");
//         },
//         (p: *Page) {
//             label("Sign in");
//         });
// });
// frame(*ui);
// assert(find_label(*ui, "Sign in") != null && find_label(*ui, "Welcome") == null);
// set(page.signed_in, true);
// frame(*ui);
// assert(find_label(*ui, "Welcome") != null && find_label(*ui, "Sign in") == null);
// ```
show :: (data: *$D, condition: (*D) -> bool, when_true: (*D), when_false: (*D) = null) {
    s := scoped_new(Show);
    s.data = data;
    s.condition = cast((data: *void) -> bool) condition;
    s.when_true = cast((data: *void)) when_true;
    s.when_false = cast((data: *void)) when_false;
    s.fragment = widget(.FRAGMENT, .GROUP, .{});
    s.wanted = create_memo(s, (s: *Show) -> bool {
        return s.condition(s.data);
    });

    create_effect(s, (s: *Show) {
        branch := ifx get(s.wanted) then s.when_true else s.when_false;

        if branch build_in(s.fragment, s.data, branch);
    });
}

// One row of an `each`, as its row procedure sees it.
//
// ```jai
// item := Each_Item.{ key = 7 };
// assert(item.key == 7);
// ```
Each_Item :: struct {
    key: u64;
    index: *Signal(int); // the row's position now; it follows the row when the list changes
}

// Build one row for each index `0..count(data) - 1`, identified by `key(data, index)`. `count` and
// `key` are tracked. When they change, rows whose key is still there keep their nodes and effects,
// rows whose key is gone are disposed and rows with a new key are built, each in a scope of its
// own. Rows that moved are reordered, not rebuilt. `row` runs once per row and is not tracked; read
// the item's data through signals so the row updates alone.
//
// - data: passed to all three procedures.
// - count: how many rows there are.
// - key: the key of the row at an index. Keys must be unique; a repeated key builds its own row.
// - row: builds the row's widgets. `item.index` follows the row's position.
//
// ```jai
// ui := headless(.{ width = 200, height = 200 });
// defer free(*ui);
// Page :: struct {
//     ids: [..] u64;
//     version: *Signal(int);
// }
// page: Page;
// defer array_free(page.ids);
// array_add(*page.ids, 10);
// array_add(*page.ids, 20);
// mount(*ui, *page, (p: *Page) {
//     p.version = create_signal(0);
//     each(p, (p: *Page) -> int {
//         get(p.version);
//         return p.ids.count;
//     },
//         (p: *Page, i: int) -> u64 {
//             return p.ids[i];
//         },
//         (p: *Page, item: *Each_Item) {
//             label(tprint("row %", item.key));
//         });
// });
// frame(*ui);
// assert(find_label(*ui, "row 20") != null);
// array_add(*page.ids, 30);
// set(page.version, 1);
// frame(*ui);
// assert(find_label(*ui, "row 30") != null);
// ```
each :: (data: *$D, count: (*D) -> int, key: (*D, int) -> u64, row: (*D, *Each_Item)) {
    e := scoped_new(Each);
    e.data = data;
    e.count = cast((data: *void) -> int) count;
    e.key = cast((data: *void, index: int) -> u64) key;
    e.row = cast((data: *void, item: *Each_Item)) row;
    e.fragment = widget(.FRAGMENT, .GROUP, .{});
    e.holder = create_scope();

    erased: *void = e;

    on_cleanup(erased, (data: *void) {
        e := cast(*Each) data;
        for e.rows free(it);
        array_free(e.rows);
    });

    enter_scope(e.holder);
    create_effect(e, each_update);
    leave_scope();
}

#scope_module

Bind :: struct {
    node: *Node;
    data: *void;
    proc: (data: *void, node: *Node);
}

Text_Bind :: struct {
    node: *Node;
    data: *void;
    text: (data: *void) -> string;
}

Show :: struct {
    data: *void;
    condition: (data: *void) -> bool;
    when_true: (data: *void);
    when_false: (data: *void);
    fragment: *Node;
    wanted: *Memo(bool);
}

Each_Row :: struct {
    item: Each_Item;
    scope: *Scope;
    fragment: *Node;
    claimed: bool;
}

Each :: struct {
    data: *void;
    count: (data: *void) -> int;
    key: (data: *void, index: int) -> u64;
    row: (data: *void, item: *Each_Item);
    fragment: *Node;
    holder: *Scope;
    rows: [..] *Each_Row;
}

// Run `build(data)` with `parent` as the open container and without tracking.
build_in :: (parent: *Node, data: *void, build: (data: *void)) {
    ui := context.ui;
    r := context.reactive;
    outer := r.current;

    r.current = null;
    array_add(*ui.stack, parent);

    build(data);

    pop(*ui.stack);
    r.current = outer;
}

each_update :: (e: *Each) {
    count := e.count(e.data);

    keys: [..] u64;
    keys.allocator = temp;

    for 0..count - 1 array_add(*keys, e.key(e.data, it));

    known: Table(u64, int);
    known.allocator = temp;

    for e.rows table_set(*known, it.item.key, it_index);

    rows: [..] *Each_Row;
    rows.allocator = temp;

    for key, index: keys {
        found := table_find_pointer(*known, key);
        row: *Each_Row;

        if found && !e.rows[found.*].claimed {
            row = e.rows[found.*];
            set(row.item.index, index);
        } else {
            row = build_row(e, key, index);
        }

        row.claimed = true;
        array_add(*rows, row);
    }

    for e.rows {
        if it.claimed continue;

        dispose(it.scope);
        free(it);
    }

    array_reset(*e.rows);

    for rows {
        it.claimed = false;
        array_add(*e.rows, it);
    }

    reorder(e);
}

build_row :: (e: *Each, key: u64, index: int) -> *Each_Row {
    row := New(Each_Row);
    row.item.key = key;

    enter_scope(e.holder);
    row.scope = create_scope();
    leave_scope();

    enter_scope(row.scope);
    defer leave_scope();

    row.item.index = create_signal(index);

    ui := context.ui;

    array_add(*ui.stack, e.fragment);
    row.fragment = widget(.FRAGMENT, .GROUP, .{});
    pop(*ui.stack);

    build_row_body(e, row);

    return row;
}

build_row_body :: (e: *Each, row: *Each_Row) {
    ui := context.ui;
    r := context.reactive;
    outer := r.current;

    r.current = null;
    array_add(*ui.stack, row.fragment);

    e.row(e.data, *row.item);

    pop(*ui.stack);
    r.current = outer;
}

// Put the row fragments in the order of `e.rows`.
reorder :: (e: *Each) {
    children := e.fragment.children;
    same := children.count == e.rows.count;

    if same {
        for e.rows {
            if children[it_index] != it.fragment {
                same = false;
                break;
            }
        }
    }

    if same return;

    array_reset(*e.fragment.children);
    for e.rows array_add(*e.fragment.children, it.fragment);

    touch_structure(e.fragment);
}
