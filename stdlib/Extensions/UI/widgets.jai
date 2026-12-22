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

    if style.background.a == 0 {
        bind(node, node, (node: *Node, bound: *Node) {
            t := theme();
            s := node.style;
            s.background = t.surface;
            s.border = t.border_width;
            s.border_color = t.outline;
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
    make_scrollbars(node);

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
    font: Font_Id;
    weight: Font_Weight; // `.SEMIBOLD` for titles and emphasis
    grow: float;
    muted: bool; // use the theme's muted text colour
    strong: bool; // use the theme's strong text colour, for a title or what is current
    accent: bool; // use the theme's accent colour, for a link or a current choice
    secondary: bool; // use the theme's secondary text colour: less than body text, more than muted
    padding: float;
    no_elide: bool; // draw all of the text even when it does not fit, instead of ending in "…"
    wrap_width: float; // points; above 0 the text wraps at spaces (and at newlines) into lines no wider than this, and the label is as wide as its longest line. 0 is one line
}

// A keyboard shortcut as a small keycap: caption-sized secondary text on a faint plate. Menus, palettes and empty states
// show their shortcuts with it.
//
// - text: the shortcut as text, such as "Cmd+P". It is copied.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     shortcut_chip("Cmd+P");
// });
// frame(*ui);
// assert(find_label(*ui, "Cmd+P") != null);
// ```
shortcut_chip :: (text: string, quiet: bool = false) -> *Node {
    chip := begin_container(.HORIZONTAL, .GROUP, .{ padding_x = 5, padding_y = 1, align = .CENTER });

    defer end_container(context.ui);

    if quiet {
        bind(chip, chip, (chip: *Node, node: *Node) {
            t := theme();
            style := node.style;

            style.radius = t.radius_small;
            style.background = with_alpha(t.text, 0.035);
            style.border = t.border_width;
            style.border_color = with_alpha(t.text, 0.06);
            set_style(node, style);
        });
    } else {
        bind(chip, chip, (chip: *Node, node: *Node) {
            t := theme();
            style := node.style;

            style.radius = t.radius_small;
            style.background = with_alpha(t.text, 0.07);
            style.border = t.border_width;
            style.border_color = t.outline;
            set_style(node, style);
        });
    }

    label(text, .{ size = caption_size(), secondary = !quiet, muted = quiet });

    return chip;
}

// One line of text. When the cell it sits in is too narrow it ends in "…" (see `fit_text`). With
// `wrap_width` set it is a paragraph instead: the text breaks into lines no wider than that, and a short
// text keeps the width it needs.
//
// - text: the text. It is copied.
// - options: size, colour, font and `wrap_width`.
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
    node.no_elide = options.no_elide;
    node.wrap_width = options.wrap_width;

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
    icon: Icon; // drawn before the caption; with an empty caption the button is just the icon
    tooltip: string; // shown after the pointer rests on the button; it is copied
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
    if options.icon != .NONE return icon_button(text, options);

    node := widget(.TEXT, .BUTTON, .{});

    set_text(node, text);
    set_label(node, text);
    node.focusable = options.enabled;
    node.animated = true;
    node.pointer = options.enabled;
    node.disabled = !options.enabled;
    if options.enabled node.on_click = options.on_click;

    look := scoped_new(Button_Look);
    look.options = options;
    bind(node, look, button_look);

    if options.tooltip.count tooltip(node, options.tooltip);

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
    style: Node_Style;
    style.align = .CENTER;
    node := begin_container(.HORIZONTAL, .CHECKBOX, style);

    defer end_container(context.ui);

    data := scoped_new(Checkbox_Data);
    data.value = value;
    data.on_change = on_change;

    node.focusable = true;
    node.animated = true;
    node.pointer = true;
    node.on_click = handler(data, (data: *Checkbox_Data) {
        set(data.value, !peek(data.value));
        if data.on_change.proc data.on_change.proc(data.on_change.data);
    });
    set_label(node, text);

    bind(node, data, (data: *Checkbox_Data, node: *Node) {
        style := node.style;
        style.gap = theme().gap / 2;
        set_style(node, style);
        set_value(node, ifx get(data.value) then "checked" else "unchecked");
    });

    box := widget(.LEAF, .CUSTOM, .{});
    box.measure = (ui: *UI_State, box: *Node) -> Vec2 {
        size := theme().control_size - 2; // a little under an icon, so it sits quietly in a row
        return .{ size, size };
    };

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
    icon: Icon; // drawn before the caption (a file, a folder)
    icon_color: Color; // alpha 0 is the theme's muted text colour
    disclosure: Disclosure; // a chevron before the icon, for the rows of a tree
}

// The chevron of a tree row. `LEAF` keeps its room, so rows with and without children line up.
//
// ```jai
// options := List_Item_Options.{ icon = .FOLDER, disclosure = .CLOSED };
// assert(options.disclosure == .CLOSED);
// ```
Disclosure :: enum u8 {
    NONE; // no chevron and no room for one
    LEAF;
    CLOSED;
    OPEN;
}

// Shows another chevron on a row made with `List_Item_Options.disclosure`, such as when its folder opens.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     list_item("src", .{ icon = .FOLDER, disclosure = .CLOSED });
// });
// frame(*ui);
// row := find_label(*ui, "src");
// set_disclosure(row, .OPEN);
// frame(*ui);
// assert(find_label(*ui, "CHEVRON_DOWN") != null);
// ```
set_disclosure :: (item: *Node, state: Disclosure) {
    parts := cast(*List_Item_Parts) item.paint_data;
    if !parts || !parts.chevron return;

    data := cast(*Icon_Data) parts.chevron.paint_data;
    kind := disclosure_icon(state);

    if data.kind == kind return;

    data.kind = kind;
    set_label(parts.chevron, tprint("%", kind));
    invalidate_paint(parts.chevron);
}

// Shows another icon (and colour; alpha 0 is the muted text colour) on a row made with `List_Item_Options.icon`,
// such as an open folder.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     list_item("src", .{ icon = .FOLDER });
// });
// frame(*ui);
// set_item_icon(find_label(*ui, "src"), .FOLDER_OPEN, icon_tint(.FOLDER_OPEN));
// frame(*ui);
// assert(find_label(*ui, "FOLDER_OPEN") != null);
// ```
set_item_icon :: (item: *Node, kind: Icon, color: Color = .{}) {
    parts := cast(*List_Item_Parts) item.paint_data;
    if !parts || !parts.icon return;

    data := cast(*Icon_Data) parts.icon.paint_data;

    data.kind = kind;
    data.options.color = color;
    data.options.muted = color.a == 0;
    set_label(parts.icon, tprint("%", kind));
    invalidate_paint(parts.icon);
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

// A one point rule down the parent: a divider between toolbar groups. `separator` gives the same in a
// column or row, but a row that centres its children leaves that one no height; this has one.
vertical_separator :: (height: float = 16) {
    style: Node_Style;
    style.background = theme().outline;
    style.width = 1;
    style.height = height;

    node := widget(.LEAF, .SEPARATOR, style);

    bind(node, node, (node: *Node, bound: *Node) {
        s := node.style;
        s.background = theme().outline;
        set_style(node, s);
    });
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
    return make_tab_bar(style, false);
}

// A tab bar on the window rather than on the editor surface: with `floating`, nothing is painted behind the tabs, so a
// panel below them shows with its own edge.
make_tab_bar :: (style: Node_Style, floating: bool) -> Widget_Container {
    s := style;
    s.clip = true;

    // Unless the style says otherwise, the tabs sit a little in from the edges, centred.
    if s.padding == 0 && s.padding_x == 0 && s.padding_y == 0 {
        s.padding_x = 4;
        s.padding_y = 3;
    }

    if s.gap == 0 s.gap = 2;
    if s.align == .STRETCH s.align = .CENTER;

    node := begin_container(.HORIZONTAL, .TAB_LIST, s);

    if style.background.a == 0 && !floating {
        bind(node, node, (node: *Node, bound: *Node) {
            s := node.style;
            s.background = theme().editor_surface;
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
    icon: Icon; // drawn before the caption
    icon_color: Color; // alpha 0 follows the caption's colour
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
    node.split_floor = options.min;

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

    node := widget(.LEAF, .SEPARATOR, .{});
    node.pointer = true;
    node.animated = true;
    node.cursor = ifx horizontal then Cursor_Kind.RESIZE_HORIZONTAL else Cursor_Kind.RESIZE_VERTICAL;
    node.paint = divider_paint;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        size := theme().divider_size;
        return ifx node.parent.axis == .HORIZONTAL then Vec2.{ size, 0 } else Vec2.{ 0, size };
    };

    data := scoped_new(Divider_Data);
    data.split = s.node;
    data.position = s.position;
    data.horizontal = horizontal;
    data.min_size = s.min_size;
    data.max_size = s.max_size;
    node.on_input = .{ divider_input, data };
}

// The look every input shares (text fields, drop-downs and the like): a soft fill a shade
// deeper than the panel with no visible border, a little lighter under the pointer, and a ring
// only while the input is being edited or has keyboard focus. Layout fields are left at zero, so
// set padding and size on the result.
//
// - node: the input; its interaction picks the hover and focus looks. Calling this from a binding
//   makes the binding follow the interaction and the theme.
// - editing: the input is taking typed text, so it shows its ring even when clicked into.
//
// ```jai
// ui := headless(.{ width = 200, height = 100 });
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     box := widget(.LEAF, .CUSTOM, .{});
//     set_style(box, input_appearance(box));
// });
// frame(*ui);
// box := find_role(*ui, .CUSTOM);
// assert(box.style.background.a > 0 && box.style.radius == default_theme().radius);
// ```
input_appearance :: (node: *Node, editing := false) -> Node_Style {
    interaction := interaction_of(node);
    ring := ifx editing || interaction.focus_visible then interaction.focus_t else 0.0;

    return input_look(interaction.hover_t, ring);
}

// Draw the box of a check box, as `checkbox` does, for widgets that paint their own: a faint fill
// and a soft edge when off; the accent with a crisp tick when on, or a dash when `mixed`.
//
// - ui: the UI whose display list gets the entries.
// - rect: the box, in points; about 14 points square reads best.
// - checked: draw the tick.
// - hover: 0 to 1, how much the pointer is on it (an interaction's `hover_t`).
// - mixed: some of what it stands for is on and some off; draws a dash instead of the tick.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// draw_checkbox(*ui, .{ 10, 10, 14, 14 }, true);
// pop_ui();
// assert(ui.draw.cmds.count > 1);
// ```
draw_checkbox :: (ui: *UI_State, rect: UI_Rect, checked: bool, hover: float = 0, mixed := false) {
    t := theme();
    r := rect;
    radius := min(t.radius_small, r.w / 3);

    if !checked && !mixed {
        fill := with_alpha(t.text, 0.04 + 0.04 * hover);
        edge := mix_color(t.surface, t.text, 0.22 + 0.14 * hover);
        draw_rect(ui, r, fill, radius, t.border_width, edge);
        return;
    }

    draw_rect(ui, r, mix_color(t.accent, t.accent_text, 0.12 * hover), radius);

    stroke := max(r.w / 8, 1.5);

    if mixed {
        draw_line(ui, .{ r.x + r.w * 0.28, r.y + r.h / 2 }, .{ r.x + r.w * 0.72, r.y + r.h / 2 }, stroke, t.accent_text);
        return;
    }

    // The tick, through points in the box's own fractions.
    tick: [3] Vec2 = .[
        .{ r.x + r.w * 0.26, r.y + r.h * 0.52 },
        .{ r.x + r.w * 0.43, r.y + r.h * 0.69 },
        .{ r.x + r.w * 0.75, r.y + r.h * 0.33 },
    ];

    draw_polyline(ui, tick, stroke, t.accent_text);
}

// Draw the box of an input with the shared input look, for widgets that paint their own.
//
// - ui: the UI whose display list gets the entries.
// - rect: the input, in points.
// - hover: 0 to 1, how much the pointer is on it.
// - ring: 0 to 1, how much it shows its focus ring (while it is edited or has keyboard focus).
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// draw_input_box(*ui, .{ 10, 10, 120, 24 }, hover = 1);
// pop_ui();
// assert(ui.draw.cmds.count > 0);
// ```
draw_input_box :: (ui: *UI_State, rect: UI_Rect, hover: float = 0, ring: float = 0) {
    paint_box(ui, rect, input_look(hover, ring));
}

// The colour a fraction `t` of the way from `a` to `b`, mixed the way the eye does (in sRGB, not in the linear values the
// theme holds). `t` 0 is `a` and 1 is `b`; alpha mixes straight.
//
// ```jai
// white := Color.{ 1, 1, 1, 1 };
// black := Color.{ 0, 0, 0, 1 };
// assert(mix_color(black, white, 0) == black);
// assert(mix_color(black, white, 1) == white);
// middle := mix_color(black, white, 0.5);
// assert(middle.r > 0.2 && middle.r < 0.3); // sRGB 50% grey is about 21% in linear light
// ```
mix_color :: (a: Color, b: Color, t: float) -> Color {
    channel :: (x: float, y: float) -> float #expand {
        from := srgb_encode(x);
        return srgb_decode(from + (srgb_encode(y) - from) * t);
    }

    return .{ channel(a.r, b.r), channel(a.g, b.g), channel(a.b, b.b), a.a + (b.a - a.a) * t };
}

#scope_module

// The height of a one-line input: a line of body text and the field padding above and below.
input_height :: (ui: *UI_State) -> float {
    t := theme();
    return font_metrics(*ui.text, .SANS, t.font_size).line_height + 2 * t.field_padding;
}

// The colours of the shared input look for an amount of hover and of focus ring.
input_look :: (hover: float, ring: float) -> Node_Style {
    t := theme();
    fill := mix_color(input_fill(t), t.surface_hover, 0.55 * hover * (1 - ring));

    style: Node_Style;
    style.radius = t.radius;
    style.background = fill;
    style.border = t.border_width;
    // A hair lighter than the fill at rest, so the edge is felt rather than seen.
    style.border_color = mix_color(mix_color(fill, t.text, 0.035), t.accent, 0.45 * ring);

    if ring > 0 {
        style.outline = with_alpha(t.accent, 0.12 * ring);
        style.outline_width = 2;
    }

    return style;
}

// Copy the colours and corners of `look` onto `style`, keeping its layout.
with_look :: (style: Node_Style, look: Node_Style) -> Node_Style {
    s := style;
    s.background = look.background;
    s.gradient = look.gradient;
    s.border = look.border;
    s.border_color = look.border_color;
    s.radius = look.radius;
    s.highlight = look.highlight;
    s.outline = look.outline;
    s.outline_width = look.outline_width;
    s.outline_offset = look.outline_offset;

    return s;
}

// The resting fill of an input: the window's colour, the deepest of the theme's surfaces.
input_fill :: (t: *Theme) -> Color {
    return mix_color(t.background, t.surface, 0.15);
}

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

List_Item_Parts :: struct {
    chevron: *Node;
    icon: *Node;
}

disclosure_icon :: (state: Disclosure) -> Icon {
    if state == {
        case .CLOSED; return .CHEVRON_RIGHT;
        case .OPEN; return .CHEVRON_DOWN;
        case; return .NONE;
    }
}

// A row with an icon: the row is a container of the chevron, the icon and the caption.
icon_list_item :: (text: string, selected: Flag, options: List_Item_Options) -> *Node {
    node := begin_container(.HORIZONTAL, .LIST_ITEM, .{ align = .CENTER });

    defer end_container(context.ui);

    node.pointer = true;
    node.animated = true;
    node.on_click = options.on_click;
    set_label(node, text);

    look := scoped_new(List_Item_Look);
    look.selected = selected;
    look.indent = options.indent;
    look.container = true;
    bind(node, look, list_item_look);

    parts := scoped_new(List_Item_Parts);

    node.paint_data = parts;

    if options.disclosure != .NONE {
        parts.chevron = icon(disclosure_icon(options.disclosure), .{ size = theme().icon_size, muted = true });
    }

    if options.icon != .NONE {
        parts.icon = icon(options.icon, .{ size = theme().control_size - 1, color = options.icon_color, muted = options.icon_color.a == 0 });
    }

    caption := label(text);

    // A selected row reads strongest; folders and files share one weight and colour.
    bind(caption, look, (look: *List_Item_Look, caption: *Node) {
        t := theme();
        style := caption.text_style;
        selected := read_flag(look.selected);

        style.color = ifx selected then t.text_strong else t.text;
        style.font = weighted(.SANS, .REGULAR);
        set_text_style(caption, style);
    });

    return node;
}

list_item_node :: (text: string, selected: Flag, options: List_Item_Options) -> *Node {
    if options.icon != .NONE || options.disclosure != .NONE return icon_list_item(text, selected, options);

    node := widget(.TEXT, .LIST_ITEM, .{});

    set_text(node, text);
    set_label(node, text);
    node.pointer = true;
    node.animated = true;
    node.on_click = options.on_click;

    look := scoped_new(List_Item_Look);
    look.selected = selected;
    look.indent = options.indent;
    bind(node, look, list_item_look);

    return node;
}

tab_node :: (text: string, active: Flag, dirty: Flag, options: Tab_Options) -> *Node {
    style: Node_Style;
    style.align = .CENTER;
    node := begin_container(.HORIZONTAL, .TAB, style);

    defer end_container(context.ui);

    node.pointer = true;
    node.animated = true;
    node.on_click = options.on_select;
    set_label(node, text);

    look := scoped_new(Tab_Look);
    look.active = active;
    look.dirty = dirty;
    look.tab = node;
    look.icon_color = options.icon_color;
    bind(node, look, tab_look);

    if options.icon != .NONE {
        tab_icon := icon(options.icon, .{ size = 14 });

        bind(tab_icon, look, (look: *Tab_Look, tab_icon: *Node) {
            data := cast(*Icon_Data) tab_icon.paint_data;
            data.options.color = ifx look.icon_color.a > 0 then look.icon_color else tab_text_color(look);
            invalidate_paint(tab_icon);
        });
    }

    caption := label(text);

    bind(caption, look, (look: *Tab_Look, caption: *Node) {
        style := caption.text_style;
        style.color = tab_text_color(look);
        style.font = weighted(.SANS, ifx read_flag(look.active) then Font_Weight.SEMIBOLD else .REGULAR);
        set_text_style(caption, style);
    });

    // A tab that can never be closed nor dirty has nothing after its caption.
    if !options.closable && !dirty.cell && !dirty.fixed return node;

    // The close button, or the unsaved dot in its place: one square slot, so every tab lines up.
    mark := widget(.LEAF, .ICON, .{});
    mark_look := scoped_new(Tab_Look);
    mark_look.active = active;
    mark_look.dirty = dirty;
    mark_look.tab = node;
    mark_look.closable = options.closable;
    mark.paint_data = mark_look;
    mark.paint = tab_mark_paint;
    mark.measure = (ui: *UI_State, mark: *Node) -> Vec2 {
        look := cast(*Tab_Look) mark.paint_data;
        size := ifx look.closable then theme().icon_size + 1 else 6.0;
        return .{ size, size };
    };

    if options.closable {
        mark.role = .BUTTON;
        mark.pointer = true;
        mark.animated = true;
        mark.on_click = options.on_close;
        set_label(mark, "Close");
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
    container: bool; // an icon row: the caption is its own node
}

Tab_Look :: struct {
    active: Flag;
    dirty: Flag;
    tab: *Node; // the tab a close button belongs to
    closable: bool;
    icon_color: Color; // alpha 0 follows the caption's colour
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
    style.font = weighted(options.font, options.weight);
    style.size = options.size;

    if style.size == 0 style.size = ifx options.font == .MONO then t.mono_size else t.font_size;

    if options.color.a > 0 {
        style.color = options.color;
    } else if options.muted {
        style.color = t.text_muted;
    } else if options.strong {
        style.color = t.text_strong;
    } else if options.accent {
        style.color = t.accent;
    } else if options.secondary {
        style.color = t.text_secondary;
    } else {
        style.color = t.text;
    }

    return style;
}

button_look :: (look: *Button_Look, node: *Node) {
    style, text_style := button_appearance(look.options, node);

    set_style(node, style);
    set_text_style(node, text_style);
}

// The style and text style of a button for its options and what the pointer does to it: a soft
// vertical gradient, a hairline border, a light line along the top and a small shadow, all easing
// between the resting, hovered and pressed looks.
button_appearance :: (options: Button_Options, node: *Node) -> Node_Style, Text_Style {
    t := theme();
    interaction := interaction_of(node);
    hover := interaction.hover_t;
    press := interaction.press_t;

    style: Node_Style;
    style.padding_x = t.padding + 2;
    style.padding_y = t.padding / 2;
    style.radius = t.radius;
    style.grow = options.grow;
    style.width = options.width;

    text_style := Text_Style.{ size = t.font_size, color = t.text };

    if !options.enabled {
        hover = 0;
        press = 0;
    }

    if options.variant == .PRIMARY {
        text_style.color = t.accent_text;
        text_style.font = .SANS_SEMIBOLD;

        top := mix_color(mix_color(t.accent, t.accent_text, 0.06 - 0.06 * hover), t.accent_text, 0.14 * press);
        bottom := mix_color(top, t.accent_text, 0.08);

        style.background = top;
        style.gradient = bottom;
        style.shadow = .{ color = with_alpha(t.shadow, t.shadow.a * 0.6 * (1 - press)), blur = 6, offset_y = 1 };
    } else if options.variant == .SUBTLE {
        style.background = with_alpha(t.surface_hover, hover * 0.9);
        style.background = mix_color(style.background, t.surface_pressed, press);
        style.radius = t.radius_small + 1;
    } else {
        raised := t.surface_raised;
        top := mix_color(mix_color(raised, t.surface_hover, hover), t.surface_pressed, press);
        bottom := mix_color(top, LINEAR_BLACK, 0.12);

        style.background = top;
        style.gradient = bottom;
        style.border = 1;
        style.border_color = t.outline;
        style.highlight = with_alpha(t.highlight, t.highlight.a * (1 - press));
    }

    if !options.enabled {
        text_style.color = t.text_muted;
        style.shadow = .{};
        style.highlight = .{};
        style.opacity = 0.6;
    }

    if interaction.focus_visible && options.enabled {
        style.outline = with_alpha(t.accent, 0.5 * interaction.focus_t);
        style.outline_width = 2;
        style.outline_offset = 1;
    }

    return style, text_style;
}

Icon_Button :: struct {
    options: Button_Options;
    icon: *Node;
    caption: *Node;
}

// A button with an icon, and a caption unless `text` is empty: a row that holds both.
icon_button :: (text: string, options: Button_Options) -> *Node {
    node := begin_container(.HORIZONTAL, .BUTTON, .{});

    defer end_container(context.ui);

    node.focusable = options.enabled;
    node.animated = true;
    node.pointer = options.enabled;
    node.disabled = !options.enabled;
    if options.enabled node.on_click = options.on_click;

    set_label(node, ifx text.count then text else tprint("%", options.icon));

    parts := scoped_new(Icon_Button);
    parts.options = options;
    parts.icon = icon(options.icon);
    if text.count parts.caption = label(text);

    bind(node, parts, (parts: *Icon_Button, node: *Node) {
        t := theme();
        style, text_style := button_appearance(parts.options, node);

        style.gap = t.gap / 2;
        style.align = .CENTER;
        style.padding_x = ifx parts.caption then t.padding + 2 else t.padding / 2 + 2;
        set_style(node, style);

        // A bare icon on a subtle button rests muted and lifts to the text colour under the pointer.
        data := cast(*Icon_Data) parts.icon.paint_data;
        data.options.color = text_style.color;

        if !parts.caption && parts.options.variant == .SUBTLE && parts.options.enabled {
            data.options.color = mix_color(t.text_muted, t.text, interaction_of(node).hover_t);
        }

        invalidate_paint(parts.icon);

        if parts.caption set_text_style(parts.caption, text_style);
    });

    if options.tooltip.count tooltip(node, options.tooltip);

    return node;
}

list_item_look :: (look: *List_Item_Look, node: *Node) {
    t := theme();
    selected := read_flag(look.selected);
    interaction := interaction_of(node);

    style: Node_Style;
    style.padding_x = t.padding + look.indent;
    style.padding_y = t.item_padding;
    style.radius = t.radius_small;

    if selected {
        style.background = mix_color(t.accent_soft, t.accent, 0.1 * interaction.hover_t);
    } else {
        style.background = with_alpha(t.surface_hover, 0.9 * interaction.hover_t);
    }

    if interaction.focus_visible {
        style.outline = with_alpha(t.accent, 0.5 * interaction.focus_t);
        style.outline_width = 2;
        style.outline_offset = 0;
    }

    if look.container style.gap = t.gap - 2;

    set_style(node, style);
    if !look.container set_text_style(node, .{ size = t.font_size, color = ifx selected then t.text_strong else t.text });

    set_value(node, ifx selected then "selected" else "");
}

// A tab is its caption with room around it. The active one sits on a soft pill and has the strong text
// colour; the others are muted, and the pointer lifts their text and shows a fainter pill.
tab_look :: (look: *Tab_Look, node: *Node) {
    t := theme();
    active := read_flag(look.active);
    hover := interaction_of(node).hover_t;

    style := node.style;
    style.padding_x = t.padding;
    style.padding_y = t.tab_padding - 3; // with the bar's own padding, as tall as a plain tab row
    style.gap = t.tab_padding - 2;
    style.radius = t.radius_small + 1;
    style.background = ifx active then with_alpha(t.text, 0.075) else with_alpha(t.text, 0.04 * hover);

    set_style(node, style);
    set_value(node, ifx active then "selected" else "");
}

// The text colour of a tab: strong when active, secondary otherwise and lifted by the pointer.
tab_text_color :: (look: *Tab_Look) -> Color {
    t := theme();
    if read_flag(look.active) return t.text_strong;

    return mix_color(t.text_secondary, t.text, 0.7 * interaction_of(look.tab).hover_t);
}

// The close button of a tab: a small cross shown on the active or hovered tab, on a faint disc
// under the pointer. A tab with unsaved changes shows a dot there instead until it is hovered.
tab_mark_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    look := cast(*Tab_Look) node.paint_data;
    r := node.rect;
    dirty := read_flag(look.dirty);
    over_tab := interaction_of(look.tab).hovered;
    active := read_flag(look.active);
    center := Vec2.{ r.x + r.w / 2, r.y + r.h / 2 };

    if look.closable {
        hover := interaction_of(node).hover_t;

        if dirty && !over_tab {
            draw_circle(ui, center, 3, ifx active then t.text else t.text_muted);
            return;
        }

        if !over_tab && !active return;

        if hover > 0 draw_rect(ui, r, with_alpha(t.text, 0.1 * hover), t.radius_small);

        arm := floor(r.w * 0.2) + 0.5;
        color := mix_color(t.text_muted, t.text, hover);

        draw_line(ui, .{ center.x - arm, center.y - arm }, .{ center.x + arm, center.y + arm }, 1.25, color);
        draw_line(ui, .{ center.x - arm, center.y + arm }, .{ center.x + arm, center.y - arm }, 1.25, color);
    } else if dirty {
        draw_circle(ui, center, 3, ifx active then t.text else t.text_muted);
    }
}

checkbox_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    data := cast(*Checkbox_Data) node.paint_data;
    r := node.rect;
    interaction := interaction_of(node.parent);

    draw_checkbox(ui, r, get(data.value), interaction.hover_t);

    if interaction.focus_visible {
        radius := min(t.radius_small, r.w / 3);
        reach := 2.0 + t.border_width;
        draw_rect(ui, .{ r.x - reach, r.y - reach, r.w + 2 * reach, r.h + 2 * reach }, .{}, radius + reach, 1.5, with_alpha(t.accent, 0.6 * interaction.focus_t));
    }
}

// Invisible at rest, since the panes' own surfaces already separate them; under the pointer a
// slim rounded line fades in, brighter while it is dragged.
divider_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    r := node.rect;
    horizontal := r.w < r.h;
    interaction := interaction_of(node);
    strength := max(interaction.hover_t, interaction.press_t);

    if strength <= 0 return;

    line := ifx horizontal then UI_Rect.{ r.x + floor(r.w / 2) - 1, r.y + 2, 2, r.h - 4 } else UI_Rect.{ r.x + 2, r.y + floor(r.h / 2) - 1, r.w - 4, 2 };

    draw_rect(ui, line, with_alpha(t.accent, (0.22 + 0.28 * interaction.press_t) * strength), 1);
}

divider_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    d := cast(*Divider_Data) data;

    if event.kind != .MOUSE_MOVE && event.kind != .MOUSE_DOWN return;

    start := ifx d.horizontal then ui.input.mouse_x else ui.input.mouse_y;
    origin := ifx d.horizontal then d.split.rect.x else d.split.rect.y;
    extent := ifx d.horizontal then d.split.rect.w else d.split.rect.h;

    bar := root_ui(ui).theme_value.divider_size;

    set(d.position, first_pane_size(start - origin - floor(bar / 2), d.min_size, d.max_size, extent, bar));
}

// `size` limited to what a split allows its first pane: at least `min_size`, at most `max_size`
// (0: whatever leaves the second pane `min_size` and the divider) of the split's `extent`.
first_pane_size :: (size: float, min_size: float, max_size: float, extent: float, bar: float) -> float {
    limit := ifx max_size > 0 then max_size else extent - min_size - bar;

    return clamp(size, min_size, max(limit, min_size));
}

// The size a split gives its fixed pane, which asks for `size`. The pane keeps it while the split
// leaves the flexible side its floor; below that the pane shrinks toward `split_min` together with
// the fixed panes nested in the flexible side (`split_give`), each by the same share of what it can
// give up.
fixed_pane_size :: (node: *Node, size: float, extent: float, bar: float) -> float {
    low := node.split_min;
    want := max(size - low, 0);
    spare := extent - bar - node.split_floor - low;
    demand := want + node.split_give;
    share := ifx demand > 0 then clamp(spare / demand, 0, 1) else 1.0;
    shared := low + want * share;

    if node.split_max > 0 shared = min(shared, node.split_max);

    return max(shared, low);
}

// The colour `t` of the way from `a` to `b`, mixed on the encoded sRGB values as a CSS gradient
// does, so the in-between shades of the theme stay the ones it was designed with.
