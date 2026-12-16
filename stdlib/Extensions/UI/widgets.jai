// Containers and the basic widgets: label, button, checkbox, list item, tabs, scroll and split.
//
// A container is declared with `for`: `for row(.{gap = 8}) { ... }` opens the row, runs the body
// once and closes the row, also when the body `break`s. The body is ordinary code in the
// caller's scope, so it can use the caller's locals without closures.
//
// Widgets are declared once, in the build procedure. What changes afterwards is bound to signals:
// the `label` that takes a text procedure, `bind`, and the selected, active and dirty flags of
// `list_item` and `tab` read signals and update their node alone.

// An open container, returned by `row`, `column` and the other containers so `for` can close it.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for row(.{ gap = 8 }) {
//         label("a");
//         label("b");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "b") != null);
// ```
Widget_Container :: struct {
    node: *Node;
}

// Close the container when its `for` body is done.
//
// - container: the container to close afterwards.
// - body: the `for` body, run once.
// - flags: the `for` flags. Unused.
for_expansion :: (container: Widget_Container, body: Code, flags: For_Flags) #expand {
    defer end_container(context.ui);
    #insert body;
}

// A container that lays its children out left to right.
//
// - style: layout and paint options for the container.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for row(.{ gap = 10 }) {
//         label("left");
//         label("right");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "right").rect.x > find_label(*ui, "left").rect.x);
// ```
row :: (style: Node_Style = .{}) -> Widget_Container {
    return .{ begin_container(.HORIZONTAL, .GROUP, style) };
}

// A container that lays its children out top to bottom.
//
// - style: layout and paint options for the container.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for column(.{ gap = 10 }) {
//         label("top");
//         label("bottom");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "bottom").rect.y > find_label(*ui, "top").rect.y);
// ```
column :: (style: Node_Style = .{}) -> Widget_Container {
    return .{ begin_container(.VERTICAL, .GROUP, style) };
}

// A container whose children overlap, each filling it (or placed by `align`).
//
// - style: layout and paint options for the container.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for stack(.{ width = 100, height = 50 }) {
//         label("under");
//         label("over");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "over").rect.y == find_label(*ui, "under").rect.y);
// ```
stack :: (style: Node_Style = .{}) -> Widget_Container {
    return .{ begin_container(.STACK, .GROUP, style) };
}

// A column on the theme's surface colour. The colour follows the theme when it changes.
//
// - style: layout and paint options for the container.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for panel(.{ padding = 8 }) {
//         label("inside");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "inside").rect.x == 8);
// ```
panel :: (style: Node_Style = .{}) -> Widget_Container {
    node := begin_container(.VERTICAL, .GROUP, style);

    if style.background.w == 0 {
        bind(node, node, (node: *Node, bound: *Node) {
            s := node.style;
            s.background = theme().surface;
            set_style(node, s);
        });
    }

    return .{ node };
}

// A container that clips its children and scrolls them with the wheel when they do not fit.
//
// - style: layout and paint options for the container.
// - axis: which way it scrolls.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for scroll(.{ height = 50 }) {
//         for 0..19 label(tprint("line %", it));
//     }
// });
// frame(*ui);
// assert(find_role(*ui, .SCROLL).content.y > 50);
// ```
scroll :: (style: Node_Style = .{}, axis: Layout_Axis = .VERTICAL) -> Widget_Container {
    node := begin_container(axis, .SCROLL, style);
    node.scrolls = true;
    node.pointer = true;
    return .{ node };
}

// What a text widget needs beyond its string.
//
// ```jai
// options := Text_Options.{ size = 22, muted = true };
// assert(options.grow == 0);
// ```
Text_Options :: struct {
    size: float; // points; 0 is the theme's size
    color: Color; // alpha 0 is the theme's text colour
    font: Font_Slot;
    grow: float;
    muted: bool; // use the theme's muted text colour
    padding: float;
}

// One line of text.
//
// - text: the text. It is copied.
// - options: size, colour and font.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     label("Hello");
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "Hello");
// ```
label :: (text: string, options: Text_Options = .{}) -> *Node {
    style: Node_Style;
    style.grow = options.grow;
    style.padding = options.padding;

    node := widget(.TEXT, .TEXT, style);

    // Its text names it, so it keeps no copy as a label (see `label_of`).
    set_text(node, text);

    look := scoped_new(Text_Look);
    look.node = node;
    look.options = options;
    effect(look, (look: *Text_Look) {
        set_text_style(look.node, resolve_text(look.options));
    });

    return node;
}

// A line of text that follows signals. `text(data)` runs as an effect: it reads signals with `get`
// and the node's text is replaced when any of them changes, with nothing else rebuilt.
//
// - data: passed to `text`.
// - text: returns the text. The node copies it.
// - options: size, colour and font.
//
// ```jai
// ui := headless();
// defer free(*ui);
// Counter :: struct {
//     count: *Signal(int);
// }
// counter: Counter;
// mount(*ui, *counter, (c: *Counter) {
//     c.count = signal(0);
//     label(c, (c: *Counter) -> string {
//         return tprint("Clicked % times", get(c.count));
//     });
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "Clicked 0 times");
// set(counter.count, 3);
// frame(*ui);
// assert(find_role(*ui, .TEXT).text == "Clicked 3 times");
// ```
label :: (data: *$D, text: (*D) -> string, options: Text_Options = .{}) -> *Node {
    node := label("", options);

    b := scoped_new(Text_Bind);
    b.node = node;
    b.data = data;
    b.text = cast((data: *void) -> string) text;

    effect(b, (b: *Text_Bind) {
        text := b.text(b.data);
        set_text(b.node, text);
    });

    return node;
}

// How a button looks.
//
// ```jai
// assert(Button_Variant.PRIMARY != .NORMAL);
// ```
Button_Variant :: enum u8 {
    NORMAL;
    PRIMARY; // the accent colour
    SUBTLE; // no background until hovered
}

// Options for `button`.
//
// ```jai
// options := Button_Options.{ variant = .PRIMARY, grow = 1 };
// assert(options.enabled);
// ```
Button_Options :: struct {
    variant: Button_Variant;
    grow: float;
    width: float;
    enabled: bool = true;
    on_click: Handler; // runs when the button is clicked, or Enter or Space press it while focused
}

// A push button.
//
// - text: the caption. It is copied.
// - options: variant, size and the click handler.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// clicks := 0;
// mount(*ui, *clicks, (n: *int) {
//     button("Go", .{ on_click = handler(n, (n: *int) {
//         n.* += 1;
//     }) });
// });
// frame(*ui);
// click(*ui, find_label(*ui, "Go"));
// frame(*ui);
// assert(clicks == 1);
// ```
button :: (text: string, options: Button_Options = .{}) -> *Node {
    node := widget(.TEXT, .BUTTON, .{});

    set_text(node, text);
    set_label(node, text);
    node.focusable = options.enabled;
    node.pointer = options.enabled;
    if options.enabled node.on_click = options.on_click;

    look := scoped_new(Button_Look);
    look.options = options;
    bind(node, look, button_look);

    return node;
}

// A check box with an optional caption, over a boolean signal. A click toggles the signal and then
// runs `on_change`.
//
// - value: the signal the box shows and flips.
// - text: the caption. It is copied.
// - on_change: runs after the box was toggled by the user.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// Form :: struct {
//     on: *Signal(bool);
// }
// form: Form;
// mount(*ui, *form, (f: *Form) {
//     f.on = signal(false);
//     checkbox(f.on, "Enabled");
// });
// frame(*ui);
// click(*ui, find_role(*ui, .CHECKBOX));
// frame(*ui);
// assert(peek(form.on));
// assert(find_role(*ui, .CHECKBOX).value == "checked");
// ```
checkbox :: (value: *Signal(bool), text: string = "", on_change: Handler = .{}) -> *Node {
    t := theme();

    style: Node_Style;
    style.gap = t.gap / 2;
    style.align = .CENTER;
    node := begin_container(.HORIZONTAL, .CHECKBOX, style);

    defer end_container(context.ui);

    data := scoped_new(Checkbox_Data);
    data.value = value;
    data.on_change = on_change;

    node.focusable = true;
    node.pointer = true;
    node.on_click = handler(data, (data: *Checkbox_Data) {
        set(data.value, !peek(data.value));
        if data.on_change.proc data.on_change.proc(data.on_change.data);
    });
    set_label(node, text);

    bind(node, data, (data: *Checkbox_Data, node: *Node) {
        set_value(node, ifx get(data.value) then "checked" else "unchecked");
    });

    box := widget(.LEAF, .CUSTOM, .{});
    box.paint_size = .{ 16, 16 };
    box.paint = checkbox_paint;
    box.paint_data = data;

    if text.count label(text);

    return node;
}

// Options for `list_item`.
//
// ```jai
// options := List_Item_Options.{ indent = 12 };
// assert(options.indent == 12);
// ```
List_Item_Options :: struct {
    indent: float;
    on_click: Handler;
}

// A row of text that is never selected.
//
// - text: the caption. It is copied.
// - options: its indent and its click handler.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     list_item("Apple", .{ indent = 8 });
// });
// frame(*ui);
// assert(find_label(*ui, "Apple").value == "");
// ```
list_item :: (text: string, options: List_Item_Options = .{}) -> *Node {
    return list_item_node(text, .{}, options);
}

// A selectable row of text that is selected while `selected` is true.
//
// - text: the caption. It is copied.
// - selected: whether the row is selected.
// - options: its indent and its click handler.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     list_item("Apple", true);
// });
// frame(*ui);
// assert(find_label(*ui, "Apple").value == "selected");
// ```
list_item :: (text: string, selected: bool, options: List_Item_Options = .{}) -> *Node {
    return list_item_node(text, flag(selected), options);
}

// A selectable row of text that follows a signal: the row updates alone when `selected` is set.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// Page :: struct {
//     picked: *Signal(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.picked = signal(false);
//     list_item("Apple", p.picked);
// });
// frame(*ui);
// set(page.picked, true);
// frame(*ui);
// assert(find_label(*ui, "Apple").value == "selected");
// ```
list_item :: (text: string, selected: *Signal(bool), options: List_Item_Options = .{}) -> *Node {
    return list_item_node(text, flag(selected), options);
}

// A selectable row of text that follows a memo, such as "the selected index is this row's".
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// Page :: struct {
//     index: *Signal(int);
//     picked: *Memo(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.index = signal(0);
//     p.picked = memo(p, (p: *Page) -> bool {
//         return get(p.index) == 1;
//     });
//     list_item("Apple", p.picked);
// });
// frame(*ui);
// set(page.index, 1);
// frame(*ui);
// assert(find_label(*ui, "Apple").value == "selected");
// ```
list_item :: (text: string, selected: *Memo(bool), options: List_Item_Options = .{}) -> *Node {
    return list_item_node(text, flag(selected), options);
}

// A one point rule across the parent's axis.
separator :: () {
    ui := context.ui;
    parent := ui.stack[ui.stack.count - 1];

    style: Node_Style;
    style.background = theme().outline;
    if parent.axis == .HORIZONTAL style.width = 1;
    else style.height = 1;

    node := widget(.LEAF, .SEPARATOR, style);

    bind(node, node, (node: *Node, bound: *Node) {
        s := node.style;
        s.background = theme().outline;
        set_style(node, s);
    });
}

// Empty space that takes `grow` shares of what is left over.
//
// ```jai
// ui := headless(.{ width = 200, height = 50 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for row() {
//         spacer();
//         label("end");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "end").rect.x > 100);
// ```
spacer :: (grow: float = 1) {
    style: Node_Style;
    style.grow = grow;
    widget(.LEAF, .GROUP, style);
}

// A row of tabs.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for tab_bar() {
//         tab("One", true);
//         tab("Two");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "One").value == "selected");
// ```
tab_bar :: (style: Node_Style = .{}) -> Widget_Container {
    s := style;
    s.clip = true;
    node := begin_container(.HORIZONTAL, .TAB_LIST, s);

    if style.background.w == 0 {
        bind(node, node, (node: *Node, bound: *Node) {
            s := node.style;
            s.background = theme().surface;
            set_style(node, s);
        });
    }

    return .{ node };
}

// Options for `tab`.
//
// ```jai
// options := Tab_Options.{ closable = true };
// assert(options.closable);
// ```
Tab_Options :: struct {
    closable: bool;
    on_select: Handler; // the tab was clicked
    on_close: Handler; // its close button was clicked
}

// A tab that is never active and never dirty.
//
// - text: the caption. It is copied.
// - options: whether it can be closed, and the handlers for a click and for its close button.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for tab_bar() {
//         tab("Notes", .{ closable = true });
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "Close") != null);
// ```
tab :: (text: string, options: Tab_Options = .{}) -> *Node {
    return tab_node(text, .{}, .{}, options);
}

// A tab that is the selected one while `active` is true.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     for tab_bar() {
//         tab("One", true);
//         tab("Two", false);
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "One").value == "selected");
// assert(find_label(*ui, "Two").value == "");
// ```
tab :: (text: string, active: bool, options: Tab_Options = .{}) -> *Node {
    return tab_node(text, flag(active), .{}, options);
}

// A tab that follows a signal: it updates alone when `active` is set.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// Page :: struct {
//     open: *Signal(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.open = signal(false);
//     for tab_bar() {
//         tab("One", p.open);
//     }
// });
// frame(*ui);
// set(page.open, true);
// frame(*ui);
// assert(find_label(*ui, "One").value == "selected");
// ```
tab :: (text: string, active: *Signal(bool), options: Tab_Options = .{}) -> *Node {
    return tab_node(text, flag(active), .{}, options);
}

// A tab that follows a memo, such as "the active document is this tab's".
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// Page :: struct {
//     index: *Signal(int);
//     open: *Memo(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.index = signal(0);
//     p.open = memo(p, (p: *Page) -> bool {
//         return get(p.index) == 0;
//     });
//     for tab_bar() {
//         tab("One", p.open);
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "One").value == "selected");
// ```
tab :: (text: string, active: *Memo(bool), options: Tab_Options = .{}) -> *Node {
    return tab_node(text, flag(active), .{}, options);
}

// A tab with an unsaved-changes dot. `active` and `dirty` are each a bool, a signal or a memo of
// bool; the tab follows them.
//
// - active: the tab is the selected one.
// - dirty: the tab has unsaved changes and shows a dot.
//
// ```jai
// ui := headless(.{ width = 300, height = 100 });
// defer free(*ui);
// Page :: struct {
//     edited: *Signal(bool);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.edited = signal(true);
//     for tab_bar() {
//         tab("Notes", true, p.edited, .{ closable = true });
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "Close") != null);
// ```
tab :: (text: string, active: $A, dirty: $D, options: Tab_Options) -> *Node {
    return tab_node(text, flag(active), flag(dirty), options);
}

// An open split, returned by `split` so `for` can lay out its two panes.
//
// ```jai
// ui := headless(.{ width = 400, height = 100 });
// defer free(*ui);
// Layout :: struct {
//     width: *Signal(float);
// }
// layout: Layout;
// mount(*ui, *layout, (l: *Layout) {
//     l.width = signal(100.0);
//     for pane: split(.HORIZONTAL, l.width) {
//         if pane == 0 label("left");
//         else label("right");
//     }
// });
// frame(*ui);
// assert(find_label(*ui, "left") != null && find_label(*ui, "right") != null);
// ```
Split_Pane :: struct {
    node: *Node;
    position: *Signal(float);
    axis: Layout_Axis;
    min_size: float;
    max_size: float;
}

// Options for `split`.
//
// ```jai
// options := Split_Options.{ min = 120 };
// assert(options.max == 0);
// ```
Split_Options :: struct {
    min: float = 80; // the smallest the first pane may be
    max: float; // the largest the first pane may be (0: no limit)
}

// Two panes with a draggable divider. `for pane: split(...)` runs its body twice, with `it` 0 for
// the first pane and 1 for the second, so a body picks what goes in each.
//
// - axis: `.HORIZONTAL` puts the panes side by side.
// - position: the signal that holds the first pane's size; the divider sets it as it is dragged.
// - options: limits on the first pane.
split :: (axis: Layout_Axis, position: *Signal(float), options: Split_Options = .{}) -> Split_Pane {
    node := begin_container(axis, .SPLIT, .{ grow = 1 });

    if peek(position) < options.min set(position, options.min);

    node.split_min = options.min;
    node.split_max = options.max;

    return .{ node, position, axis, options.min, options.max };
}

// Lay out the two panes of a split and the divider between them, running the `for` body twice: with `it` 0 for the first pane and 1 for the second.
//
// - s: the split, from `split`.
// - body: the `for` body, which fills the pane `it` names.
// - flags: the `for` flags. Unused.
for_expansion :: (s: Split_Pane, body: Code, flags: For_Flags) #expand {
    ui := context.ui;

    defer end_container(ui);

    first_style: Node_Style;
    first_style.clip = true;

    first := begin_container(.VERTICAL, .GROUP, first_style);
    look := scoped_new(Split_Look);
    look.position = s.position;
    look.horizontal = s.axis == .HORIZONTAL;
    bind(first, look, (look: *Split_Look, first: *Node) {
        style := first.style;

        if look.horizontal style.width = get(look.position);
        else style.height = get(look.position);

        set_style(first, style);
    });
    `it := 0;
    #insert body;
    end_container(ui);

    divider(s);

    begin_container(.VERTICAL, .GROUP, .{ grow = 1, clip = true });
    `it = 1;
    #insert body;
    end_container(ui);
}

// The draggable bar between the two panes of a split. `for` over a split places it itself.
divider :: (s: Split_Pane) {
    horizontal := s.axis == .HORIZONTAL;

    style: Node_Style;

    if horizontal style.width = DIVIDER_WIDTH;
    else style.height = DIVIDER_WIDTH;

    node := widget(.LEAF, .SEPARATOR, style);
    node.pointer = true;
    node.cursor = ifx horizontal then Cursor_Kind.RESIZE_HORIZONTAL else Cursor_Kind.RESIZE_VERTICAL;
    node.paint = divider_paint;

    data := scoped_new(Divider_Data);
    data.split = s.node;
    data.position = s.position;
    data.horizontal = horizontal;
    data.min_size = s.min_size;
    data.max_size = s.max_size;
    node.on_input = .{ divider_input, data };
}

#scope_module

// Whether something is true: a constant, a signal or a memo of bool. A widget that reads it inside
// an effect updates alone when the signal changes.
Flag :: struct {
    cell: *Cell;
    fixed: bool;
}

flag :: (value: bool) -> Flag {
    return .{ fixed = value };
}

flag :: (s: *Signal(bool)) -> Flag {
    return .{ cell = s };
}

flag :: (m: *Memo(bool)) -> Flag {
    return .{ cell = m };
}

read_flag :: (f: Flag) -> bool {
    if !f.cell return f.fixed;
    if f.cell.kind == .SIGNAL return get(cast(*Signal(bool)) f.cell);

    return get(cast(*Memo(bool)) f.cell);
}

Text_Bind :: struct {
    node: *Node;
    data: *void;
    text: (data: *void) -> string;
}

list_item_node :: (text: string, selected: Flag, options: List_Item_Options) -> *Node {
    node := widget(.TEXT, .LIST_ITEM, .{});

    set_text(node, text);
    set_label(node, text);
    node.pointer = true;
    node.on_click = options.on_click;

    look := scoped_new(List_Item_Look);
    look.selected = selected;
    look.indent = options.indent;
    bind(node, look, list_item_look);

    return node;
}

tab_node :: (text: string, active: Flag, dirty: Flag, options: Tab_Options) -> *Node {
    t := theme();

    style: Node_Style;
    style.padding_x = t.padding + 2;
    style.padding_y = TAB_PADDING;
    style.gap = TAB_PADDING;
    style.align = .CENTER;
    node := begin_container(.HORIZONTAL, .TAB, style);

    defer end_container(context.ui);

    node.pointer = true;
    node.on_click = options.on_select;
    set_label(node, text);

    look := scoped_new(Tab_Look);
    look.active = active;
    look.dirty = dirty;
    bind(node, look, tab_look);

    caption := label(text);

    bind(caption, look, (look: *Tab_Look, caption: *Node) {
        style := caption.text_style;
        style.color = ifx read_flag(look.active) then theme().text else theme().text_muted;
        set_text_style(caption, style);
    });

    if options.closable {
        close := widget(.TEXT, .BUTTON, .{ padding_x = 3 });

        set_label(close, "Close");
        close.pointer = true;
        close.on_click = options.on_close;

        close_look := scoped_new(Tab_Look);
        close_look.dirty = dirty;
        bind(close, close_look, (look: *Tab_Look, close: *Node) {
            dirty := read_flag(look.dirty);
            set_text(close, ifx dirty then "●" else "×");

            hot := interaction_of(close).hovered || dirty;
            set_text_style(close, .{ size = theme().font_size, color = ifx hot then theme().text else theme().text_muted });
        });
    } else {
        dot := widget(.TEXT, .TEXT, .{});

        bind(dot, look, (look: *Tab_Look, dot: *Node) {
            set_text(dot, ifx read_flag(look.dirty) then "●" else "");
            set_text_style(dot, .{ size = theme().font_size, color = theme().text });
        });
    }

    return node;
}

Text_Look :: struct {
    node: *Node;
    options: Text_Options;
}

Button_Look :: struct {
    options: Button_Options;
}

List_Item_Look :: struct {
    selected: Flag;
    indent: float;
}

Tab_Look :: struct {
    active: Flag;
    dirty: Flag;
}

Split_Look :: struct {
    position: *Signal(float);
    horizontal: bool;
}

Checkbox_Data :: struct {
    value: *Signal(bool);
    on_change: Handler;
}

Divider_Data :: struct {
    split: *Node;
    position: *Signal(float);
    horizontal: bool;
    min_size: float;
    max_size: float;
}

resolve_text :: (options: Text_Options) -> Text_Style {
    t := theme();
    style: Text_Style;
    style.font = options.font;
    style.size = options.size;

    if style.size == 0 style.size = ifx options.font == .MONO then t.mono_size else t.font_size;

    if options.color.w > 0 {
        style.color = options.color;
    } else if options.muted {
        style.color = t.text_muted;
    } else {
        style.color = t.text;
    }

    return style;
}

button_look :: (look: *Button_Look, node: *Node) {
    t := theme();
    options := look.options;
    interaction := interaction_of(node);

    style: Node_Style;
    style.padding_x = t.padding + 2;
    style.padding_y = t.padding / 2;
    style.radius = t.radius;
    style.grow = options.grow;
    style.width = options.width;

    text_style := Text_Style.{ size = t.font_size, color = t.text };
    base: Color;

    if options.variant == .PRIMARY {
        base = t.accent;
        text_style.color = t.accent_text;
    } else if options.variant == .NORMAL {
        base = t.surface_raised;
    }

    color := base;

    if !options.enabled {
        text_style.color = t.text_muted;
    } else if interaction.pressed {
        color = ifx options.variant == .PRIMARY then mix_color(base, hex(0x000000), 0.15) else t.surface_pressed;
    } else if interaction.hovered {
        color = ifx options.variant == .PRIMARY then mix_color(base, hex(0xFFFFFF), 0.12) else t.surface_hover;
    }

    style.background = color;

    if interaction.focused && options.enabled {
        style.border = 1;
        style.border_color = t.accent;
    }

    set_style(node, style);
    set_text_style(node, text_style);
}

list_item_look :: (look: *List_Item_Look, node: *Node) {
    t := theme();
    selected := read_flag(look.selected);

    style: Node_Style;
    style.padding_x = t.padding + look.indent;
    style.padding_y = 3;
    style.radius = 3;

    if selected {
        style.background = with_alpha(t.accent, 0.35);
    } else if interaction_of(node).hovered {
        style.background = t.surface_hover;
    }

    set_style(node, style);
    set_text_style(node, .{ size = t.font_size, color = t.text });
    set_value(node, ifx selected then "selected" else "");
}

tab_look :: (look: *Tab_Look, node: *Node) {
    t := theme();
    active := read_flag(look.active);

    style := node.style;
    style.background = ifx active then t.background else t.surface;
    if !active && interaction_of(node).hovered style.background = t.surface_hover;

    set_style(node, style);
    set_value(node, ifx active then "selected" else "");
}

checkbox_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    data := cast(*Checkbox_Data) node.paint_data;
    r := node.rect;

    if get(data.value) {
        draw_rect(ui, r, t.accent, 3);
        mark := Text_Style.{ size = 13, color = t.accent_text };
        width := text_width(*ui.text, "✓", mark);
        draw_text(ui, r.x + (r.w - width) / 2, r.y + (r.h - font_metrics(*ui.text, .SANS, 13).line_height) / 2, "✓", mark);
    } else {
        draw_rect(ui, r, t.surface_raised, 3, 1, t.outline);
    }
}

divider_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    r := node.rect;
    horizontal := r.w < r.h;
    line := ifx horizontal then UI_Rect.{ r.x + r.w / 2, r.y, 1, r.h } else UI_Rect.{ r.x, r.y + r.h / 2, r.w, 1 };

    draw_rect(ui, line, t.outline);

    interaction := interaction_of(node);
    if interaction.hovered || interaction.pressed draw_rect(ui, r, with_alpha(t.accent, 0.25));
}

divider_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    d := cast(*Divider_Data) data;

    if event.kind != .MOUSE_MOVE && event.kind != .MOUSE_DOWN return;

    start := ifx d.horizontal then ui.input.mouse_x else ui.input.mouse_y;
    origin := ifx d.horizontal then d.split.rect.x else d.split.rect.y;
    extent := ifx d.horizontal then d.split.rect.w else d.split.rect.h;

    set(d.position, first_pane_size(start - origin - 2, d.min_size, d.max_size, extent));
}

// `size` limited to what a split allows its first pane: at least `min_size`, at most `max_size`
// (0: whatever leaves the second pane `min_size` and the divider) of the split's `extent`.
first_pane_size :: (size: float, min_size: float, max_size: float, extent: float) -> float {
    limit := ifx max_size > 0 then max_size else extent - min_size - DIVIDER_WIDTH;

    return clamp(size, min_size, max(limit, min_size));
}

mix_color :: (a: Color, b: Color, t: float) -> Color {
    return .{ a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t, a.w + (b.w - a.w) * t };
}

TAB_PADDING :: 6;
DIVIDER_WIDTH :: 5;
