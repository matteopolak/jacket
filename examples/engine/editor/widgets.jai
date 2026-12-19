// Editing widgets the UI library does not have: a number field that scrubs on drag and types on
// double-click (or click), axis-tagged vector fields, a check box, a drop-down, a colour swatch with
// a picker, string fields, and asset and entity slots that take drops and open a searchable list.
// Each edits a `Field` of an `Edit_Target` through `inspector_edit.jai`, so every change is undoable
// and reaches every selected entity, and repaints from the value in memory whenever the editor's
// values change.

AXIS_X :: Color.{ 0.941, 0.278, 0.310, 1 };
AXIS_Y :: Color.{ 0.518, 0.839, 0.239, 1 };
AXIS_Z :: Color.{ 0.239, 0.529, 0.980, 1 };

ROW_HEIGHT :: 24.0;
INPUT_HEIGHT :: 22.0;

// --- Drawing helpers ---

// The theme's text style at the control size.
control_text :: (muted := false) -> Text_Style {
    t := theme();
    return .{ font = .SANS, size = t.font_size, color = ifx muted then t.text_muted else t.text };
}

// The smaller style of labels and tags.
small_text :: (color: Color) -> Text_Style {
    return .{ font = .SANS, size = theme().font_size - 1, color = color };
}

// A number as short text: integers whole, floats with up to three decimals and no padding.
//
// ```jai
// assert(format_number(4, false) == "4");
// assert(format_number(2.5, false) == "2.5");
// ```
format_number :: (value: float64, integer: bool) -> string {
    if integer return tprint("%", cast(s64) floor(value + 0.5));

    // Dropped zeros leave spaces behind so columns line up; a number in a field wants none.
    return trim_right(tprint("%", formatFloat(value, trailing_width = 3, zero_removal = .YES)));
}

// Draws `text` vertically centred in `rect`, cut to fit with "…". Returns the width drawn.
draw_text_in :: (ui: *UI_State, rect: UI_Rect, x: float, text: string, style: Text_Style, align_right := false) -> float {
    shown := elide(ui, text, style, rect.x + rect.w - x);
    width := text_width(*ui.text, shown, style);
    metrics := font_metrics(*ui.text, style.font, style.size);

    left := ifx align_right then rect.x + rect.w - width else x;

    draw_text(ui, left, rect.y + (rect.h - metrics.line_height) / 2, shown, style);

    return width;
}

// Draws text centred in `rect`.
draw_text_centered :: (ui: *UI_State, rect: UI_Rect, text: string, style: Text_Style) {
    shown := elide(ui, text, style, rect.w);
    width := text_width(*ui.text, shown, style);
    draw_text_in(ui, rect, rect.x + (rect.w - width) / 2, shown, style);
}

// A small tile behind an icon, tinted.
draw_icon_tile :: (ui: *UI_State, rect: UI_Rect, kind: Icon, tint: Color) {
    t := theme();
    color := ifx tint.a > 0 then tint else t.text_muted;

    draw_rect(ui, rect, faded(color, 0.14), 4, 1, faded(color, 0.28));
    draw_icon(ui, kind, inset(rect, max((rect.w - 14) / 2, 2)), color);
}

// --- Number fields ---

// What a number widget works on. Quaternions are edited as Euler degrees, one lane each.
Value_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    lane: s32 = -1; // QUATERNION: 0 pitch, 1 yaw, 2 roll; otherwise -1
    tag: string; // "X": a coloured tag on the left that scrubs the value
    tag_color: Color;
    click_types: bool; // a click without a drag starts typing (vector lanes); else a double-click does
    session: Edit_Session;
    pressed: bool;
    started: bool; // the scrub has begun
    in_tag: bool;
    start_x: float;
    start_value: float64;
    typing: *Signal(bool);
    edit: Text_Edit;
    node: *Node;
    prev_input: Input_Handler;
    was_focused: bool;
    finished: bool;
}

// The value a number widget shows, and whether its target still exists.
value_of :: (w: *Value_Widget) -> float64, bool {
    base := target_base(w.ed.game, w.target);
    if !base return 0, false;

    if w.lane >= 0 {
        euler := quat_to_degrees((cast(*Quat) (base + w.field.offset)).*);
        return euler.e[w.lane], true;
    }

    return read_number(w.field, base), true;
}

// The value limited to the field's range.
limited :: (w: *Value_Widget, value: float64) -> float64 {
    if w.field.has_range && w.field.kind != .QUATERNION return clamp(value, w.field.low, w.field.high);
    return value;
}

// Writes a number to every target of the open session.
write_value :: (w: *Value_Widget, value: float64) {
    v := limited(w, value);

    if w.lane >= 0 {
        session_write_lane(*w.session, w.lane, cast(float) v);
        return;
    }

    scratch: [8] u8;
    flat := w.field;
    flat.offset = 0;
    write_number(flat, scratch.data, v);
    session_write(*w.session, .{ w.field.size, scratch.data });
}

// Sets the value as one undo step (typed in).
commit_value :: (w: *Value_Widget, value: float64) {
    session_begin(*w.session, w.ed, w.target, w.field);
    write_value(w, value);
    session_end(*w.session);
}

number_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Value_Widget) node.paint_data;

    get(w.ed.values_signal);
    t := theme();

    value, ok := value_of(w);
    mixed := ok && field_is_mixed(w.ed, w.target, w.field);
    interaction := interaction_of(node);
    r := node.rect;

    draw_input_box(ui, r, interaction.hover_t, ifx w.session.open then 1.0 else 0.0);

    body := r;

    if w.tag.count {
        // The axis shows as a slim bar of its colour on the left edge; the letter is only the label.
        bar := UI_Rect.{ r.x + 3, r.y + 5, 2, r.h - 10 };
        draw_rect(ui, bar, faded(w.tag_color, ifx w.session.open || interaction.hovered then 1.0 else 0.75), 1);

        body = .{ r.x + 6, r.y, r.w - 8, r.h };
    }

    if ok && w.field.has_range && w.lane < 0 && w.field.high > w.field.low && !mixed {
        fraction := clamp(cast(float) ((value - w.field.low) / (w.field.high - w.field.low)), 0, 1);
        // The range shows as a soft fill behind the value, with a thin edge where it ends.
        inner := UI_Rect.{ r.x + 1, r.y + 1, r.w - 2, r.h - 2 };
        fill_w := inner.w * fraction;

        draw_rect(ui, .{ inner.x, inner.y, fill_w, inner.h }, with_alpha(t.text, ifx interaction.hovered || w.session.open then 0.12 else 0.08), 3);

        if fraction > 0.01 && fraction < 0.99 {
            draw_rect(ui, .{ inner.x + fill_w - 1, inner.y + 3, 1.5, inner.h - 6 }, with_alpha(t.text, ifx interaction.hovered || w.session.open then 0.5 else 0.25), 0);
        }
    }

    text := ifx !ok then "-" else ifx mixed then "—" else format_number(value, w.field.kind == .INT);

    draw_text_centered(ui, body, text, control_text(mixed));
}

// The step per pixel of a scrub for a value of this size.
scrub_step :: (w: *Value_Widget, mods: Modifiers) -> float64 {
    step := ifx w.field.kind == .INT then 0.2 else max(abs(w.start_value) * 0.005, 0.01);
    if w.field.has_range step = (w.field.high - w.field.low) / 400;

    if mods.shift step *= 0.1;
    if mods.ctrl step *= 10;

    return step;
}

// The value a pointer position means on a ranged slider (integers snap to whole numbers).
slider_value :: (w: *Value_Widget, node: *Node, x: float) -> float64 {
    fraction := clamp((x - node.rect.x - 5) / max(node.rect.w - 10, 1), 0, 1);
    return w.field.low + (w.field.high - w.field.low) * fraction;
}

// The slider and the scrub: with a range the pointer's position sets the value; without, dragging
// scrubs it (from the tag only, for vector lanes, which a click types into).
number_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    w := cast(*Value_Widget) data;
    x := ui.input.mouse_x;
    slider := w.field.has_range && w.lane < 0;

    if event.kind == {
        case .MOUSE_DOWN;
            if event.button != .LEFT return;

            w.pressed = true;
            w.started = false;
            w.start_x = x;
            w.in_tag = x < node.rect.x + 19;
            w.start_value, _ = value_of(w);

            if slider {
                session_begin(*w.session, w.ed, w.target, w.field);
                w.started = true;
                write_value(w, slider_value(w, node, x));
            }

        case .MOUSE_MOVE;
            if !w.pressed return;

            if !w.started && abs(x - w.start_x) > 2 && (w.in_tag || !w.click_types) {
                session_begin(*w.session, w.ed, w.target, w.field);
                w.started = true;
            }

            if !w.started return;

            if slider write_value(w, slider_value(w, node, x));
            else write_value(w, w.start_value + (x - w.start_x) * scrub_step(w, event.mods));

        case .MOUSE_UP;
            if !w.pressed return;

            w.pressed = false;

            if w.started session_end(*w.session);
            else if w.click_types number_begin_typing(w);

            w.started = false;

        case; // keys and text go to the typed field, not the slider
    }
}

// Opens the typed-number field of a number widget.
number_begin_typing :: (w: *Value_Widget) {
    value, _ := value_of(w);

    set_contents(*w.edit, format_number(value, w.field.kind == .INT));
    select_all(*w.edit);
    w.finished = false;
    w.was_focused = false;
    set(w.typing, true);
}

// Applies what was typed.
number_submit :: (w: *Value_Widget) {
    if w.finished return;

    w.finished = true;

    value, ok := string_to_float64(contents(*w.edit));
    if ok commit_value(w, value);

    set(w.typing, false);
}

// Escape leaves the typed field without applying it; every other key goes to the field.
number_typing_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    w := cast(*Value_Widget) data;

    if event.kind == .KEY && event.key == .ESCAPE {
        w.finished = true;
        set(w.typing, false);
        return;
    }

    if w.prev_input.proc w.prev_input.proc(w.prev_input.data, ui, node, event);
}

// Applies the typed value when the field loses focus.
number_focus_watch :: (w: *Value_Widget, node: *Node) {
    focused := interaction_of(node).focused;

    if focused {
        w.was_focused = true;
    } else if w.was_focused {
        number_submit(w);
    }
}

// A slider that scrubs on drag and takes typed numbers on double-click, for a number `field` (or
// one `lane` of a quaternion's Euler angles). `tag` puts a coloured letter on its left.
number_widget :: (ed: *Editor, target: Edit_Target, field: Field, lane: s32 = -1, tag := "", tag_color := Color.{}, click_types := false) {
    w := scoped_new(Value_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.lane = lane;
    w.tag = tag;
    w.tag_color = tag_color;
    w.click_types = click_types;
    w.typing = signal(false);
    w.edit.single_line = true;

    on_cleanup(w, (w: *Value_Widget) {
        session_free(*w.session);
        free(*w.edit);
    });

    for stack(.{ grow = 1, min_width = 44, height = INPUT_HEIGHT }) {
        show(w, (w: *Value_Widget) -> bool {
            return get(w.typing);
        }, (w: *Value_Widget) {
            node := text_field(*w.edit, .{ grow = 1, on_submit = handler(w, number_submit) });

            w.prev_input = node.on_input;
            node.on_input = .{ number_typing_input, w };
            bind(node, w, number_focus_watch);
            focus_node(context.ui, node);
        }, (w: *Value_Widget) {
            node := widget(.LEAF, .CUSTOM, .{ grow = 1, min_width = 44, height = INPUT_HEIGHT });
            node.pointer = true;
            node.cursor = .RESIZE_HORIZONTAL;
            node.paint = number_paint;
            node.paint_data = w;
            node.on_input = .{ number_input, w };
            if !w.click_types node.on_double_click = handler(w, number_begin_typing);

            set_label(node, w.field.label);
            w.node = node;
        });
    }
}

// --- Check box ---

Toggle_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
}

toggle_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Toggle_Widget) node.paint_data;

    get(w.ed.values_signal);

    base := target_base(w.ed.game, w.target);
    on := base != null && (cast(*bool) (base + w.field.offset)).*;
    mixed := base != null && field_is_mixed(w.ed, w.target, w.field);

    box := UI_Rect.{ node.rect.x + 1, floor(node.rect.y + (node.rect.h - 14) / 2), 14, 14 };

    draw_checkbox(ui, box, on && !mixed, interaction_of(node).hover_t, mixed);
}

toggle_click :: (w: *Toggle_Widget) {
    base := target_base(w.ed.game, w.target);
    if !base return;

    on := !(cast(*bool) (base + w.field.offset)).*;
    if field_is_mixed(w.ed, w.target, w.field) on = true;

    edit_all(w.ed, w.target, w.field, bytes_of(*on));
}

// A check box over a BOOL field.
toggle_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    w := scoped_new(Toggle_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;

    node := widget(.LEAF, .CHECKBOX, .{ width = 20, height = INPUT_HEIGHT });
    node.pointer = true;
    node.focusable = true;
    node.paint = toggle_paint;
    node.paint_data = w;
    node.on_click = handler(w, toggle_click);
    set_label(node, w.field.label);
}

// --- Drop-down ---

Enum_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    selected: *Signal(int);
}

// Shows the enum value in memory in the drop-down (undo changes it).
enum_sync :: (w: *Enum_Widget) {
    get(w.ed.values_signal);

    base := target_base(w.ed.game, w.target);
    index := -1;

    if base && !field_is_mixed(w.ed, w.target, w.field) {
        current := read_enum_value(w.field, base);
        for w.field.enum_info.values if it == current index = it_index;
    }

    set(w.selected, index);
}

enum_chosen :: (w: *Enum_Widget) {
    index := peek(w.selected);
    if index < 0 || index >= w.field.enum_info.values.count return;

    scratch: [8] u8;
    flat := w.field;
    flat.offset = 0;
    write_enum_value(flat, scratch.data, w.field.enum_info.values[index]);

    edit_all(w.ed, w.target, w.field, .{ w.field.size, scratch.data });
}

// A drop-down over an ENUM field: shows the value and lists every value when clicked.
enum_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    w := scoped_new(Enum_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.selected = signal(-1);

    names: [..] string;
    names.allocator = temp;
    for field.enum_info.names array_add(*names, pretty_name(it));

    node := dropdown(names, w.selected, .{ on_change = handler(w, enum_chosen) });
    s := node.style;
    s.grow = 1;
    s.height = INPUT_HEIGHT;
    s.padding_y = 0;
    set_style(node, s);
    set_label(node, field.label);

    effect(w, enum_sync);
}

Flag_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    flag: s64;
}

flag_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Flag_Widget) node.paint_data;

    get(w.ed.values_signal);

    base := target_base(w.ed.game, w.target);
    on := base != null && (read_enum_value(w.field, base) & w.flag) == w.flag;

    box := UI_Rect.{ node.rect.x + 1, floor(node.rect.y + (node.rect.h - 14) / 2), 14, 14 };

    draw_checkbox(ui, box, on, interaction_of(node).hover_t);
    draw_text_in(ui, node.rect, box.x + box.w + 8, pretty_name(node.label), control_text());
}

flag_click :: (w: *Flag_Widget) {
    base := target_base(w.ed.game, w.target);
    if !base return;

    scratch: [8] u8;
    flat := w.field;
    flat.offset = 0;
    write_enum_value(flat, scratch.data, read_enum_value(w.field, base) ^ w.flag);

    edit_all(w.ed, w.target, w.field, .{ w.field.size, scratch.data });
}

// Check boxes for the flags of an `enum_flags` field.
flags_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    for column(.{ grow = 1 }) {
        for name, index: field.enum_info.names {
            flag := field.enum_info.values[index];
            if flag == 0 continue;

            w := scoped_new(Flag_Widget);
            w.ed = ed;
            w.target = target;
            w.field = field;
            w.flag = flag;

            node := widget(.LEAF, .CHECKBOX, .{ grow = 1, height = ROW_HEIGHT });
            node.pointer = true;
            node.focusable = true;
            node.paint = flag_paint;
            node.paint_data = w;
            node.on_click = handler(w, flag_click);
            set_label(node, name);
        }
    }
}

// --- Colour ---

Color_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    value: *Signal(Color); // what the open picker edits
    session: Edit_Session;
    popup: Popup;
    link: *Color_Link;
    node: *Node;
}

// The colour a COLOR field holds.
color_of :: (w: *Color_Widget) -> Color {
    base := target_base(w.ed.game, w.target);
    if !base return .{};

    return (cast(*Color) (base + w.field.offset)).*;
}

color_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Color_Widget) node.paint_data;

    get(w.ed.values_signal);
    t := theme();

    c := color_of(w);
    r := node.rect;

    draw_input_box(ui, r, interaction_of(node).hover_t, ifx is_open(w.popup) then 1.0 else 0.0);

    swatch := UI_Rect.{ r.x + 3, r.y + 3, 34, r.h - 6 };

    draw_checkerboard(ui, swatch, 4, 3);

    // The left half is the colour as it is, the right half shows what alpha does to it.
    opaque := UI_Rect.{ swatch.x, swatch.y, swatch.w / 2, swatch.h };

    draw_rect(ui, opaque, .{ c.r, c.g, c.b, 1 }, 3);
    draw_rect(ui, .{ swatch.x + swatch.w / 2, swatch.y, swatch.w / 2, swatch.h }, c, 3);
    draw_rect(ui, swatch, .{}, 3, 1, faded(t.outline, 0.9));

    mixed := field_is_mixed(w.ed, w.target, w.field);
    text := ifx mixed then "—" else color_hex(c);

    draw_text_in(ui, r, swatch.x + swatch.w + 8, text, .{ font = .MONO, size = t.mono_size, color = ifx mixed then t.text_muted else t.text });
}

// Connects an open picker to its widget. The widget may go (the inspector rebuilds) while the
// picker is still open; it then clears `w`, and the picker's handlers do nothing.
Color_Link :: struct {
    w: *Color_Widget;
}

// The picker changed the colour: write it to every target.
color_changed :: (link: *Color_Link) {
    w := link.w;
    if !w return;

    c := peek(w.value);

    if !w.session.open session_begin(*w.session, w.ed, w.target, w.field);

    session_write(*w.session, bytes_of(*c));
}

// The picker closed: the edits so far are one undo step.
color_closed :: (link: *Color_Link) {
    if link.w {
        session_end(*link.w.session);
        link.w.link = null;
    }

    Basic.free(link);
}

// Shows the colour in memory in the picker's signal (undo changes it), and makes it what a drag
// from the swatch carries.
color_sync :: (w: *Color_Widget) {
    get(w.ed.values_signal);

    c := color_of(w);
    set(w.value, c);
    update_drag_source(w.node, color_hex(c), color_payload(c));
}

// A colour dropped on the swatch: the field takes it, as one undo step.
color_drop :: (w: *Color_Widget, payload: *Drag_Payload, info: Drop_Info) {
    drop_color(w.ed, w.target, w.field, payload);
}

color_open :: (w: *Color_Widget) {
    if is_open(w.popup) {
        close_popup(w.popup);
        return;
    }

    set(w.value, color_of(w));

    link := New(Color_Link);
    link.w = w;
    w.link = link;

    w.popup = color_picker_popup(w.ed.ui, w.node.rect, w.value, .{ on_change = handler(link, color_changed) }, handler(link, color_closed));
}

// A colour swatch over a COLOR field with its hex value; clicking opens the picker.
color_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    w := scoped_new(Color_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.value = signal(Color.{});

    on_cleanup(w, (w: *Color_Widget) {
        session_free(*w.session);
        if w.link w.link.w = null;
        close_popup(w.popup);
    });

    node := widget(.LEAF, .CUSTOM, .{ grow = 1, height = INPUT_HEIGHT, min_width = 80 });
    node.pointer = true;
    node.focusable = true;
    node.paint = color_paint;
    node.paint_data = w;
    node.on_click = handler(w, color_open);
    set_label(node, field.label);
    drag_source(node, COLOR_PAYLOAD, color_hex(color_of(w)), color_payload(color_of(w)));
    drop_target(node, COLOR_PAYLOAD, drop_handler(w, color_drop));
    w.node = node;

    effect(w, color_sync);
}

// The float field for one lane of a vector, so a vector edits as several number widgets.
lane_field :: (field: Field, lane: s32, low: float, high: float) -> Field {
    f := field;
    f.kind = .FLOAT;
    f.offset = field.offset + lane * 4;
    f.size = 4;
    f.label = intern(tprint("%.%", field.label, lane));
    f.has_range = field.has_range;
    f.low = field.low;
    f.high = field.high;

    if low != high {
        f.has_range = true;
        f.low = low;
        f.high = high;
    }

    return f;
}

// --- Vectors, strings ---

// A row of tagged number fields, one per lane. A quaternion shows Euler degrees.
vector_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    lanes: s32 = 2;
    if field.kind == .VECTOR3 || field.kind == .QUATERNION lanes = 3;
    if field.kind == .VECTOR4 lanes = 4;

    names := string.["X", "Y", "Z", "W"];
    colors := Color.[AXIS_X, AXIS_Y, AXIS_Z, .{ 0.7, 0.7, 0.75, 1 }];

    for row(.{ gap = 3, grow = 1, align = .CENTER }) {
        for lane: 0..lanes - 1 {
            if field.kind == .QUATERNION {
                number_widget(ed, target, field, cast(s32) lane, names[lane], colors[lane], true);
            } else {
                number_widget(ed, target, lane_field(field, cast(s32) lane, 0, 0), -1, names[lane], colors[lane], true);
            }
        }
    }
}

String_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    edit: Text_Edit;
    node: *Node;
    source: *Node; // the field's label, dragged to copy its text elsewhere
}

string_submit :: (w: *String_Widget) {
    s := intern(contents(*w.edit));
    edit_all(w.ed, w.target, w.field, bytes_of(*s));
}

// Shows the string in memory while the field is not being typed in (undo changes it), and makes
// it what a drag from the field's label carries.
string_refresh :: (w: *String_Widget) {
    get(w.ed.values_signal);

    base := target_base(w.ed.game, w.target);
    if !base return;

    text := (cast(*string) (base + w.field.offset)).*;
    if w.source update_drag_source(w.source, text, 0);

    if context.ui.focus == w.node return;
    if contents(*w.edit) != text set_contents(*w.edit, text);
}

// Text dropped on the field: it takes it, as one undo step.
string_drop :: (w: *String_Widget, payload: *Drag_Payload, info: Drop_Info) {
    drop_text(w.ed, w.target, w.field, payload);
}

// A text field over a STRING field; Enter applies it. Dropping text on it sets it; dragging
// `source` (the field's label) carries its text to another string field.
string_widget :: (ed: *Editor, target: Edit_Target, field: Field, source: *Node = null) {
    w := scoped_new(String_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.source = source;
    w.edit.single_line = true;

    on_cleanup(w, (w: *String_Widget) {
        free(*w.edit);
    });

    base := target_base(ed.game, target);
    if base set_contents(*w.edit, (cast(*string) (base + field.offset)).*);
    if source drag_source(source, TEXT_PAYLOAD, contents(*w.edit));

    w.node = text_field(*w.edit, .{ grow = 1, on_submit = handler(w, string_submit), on_change = handler(w, string_submit) });
    set_label(w.node, field.label);
    drop_target(w.node, TEXT_PAYLOAD, drop_handler(w, string_drop));
    effect(w, string_refresh);
}

// --- Asset and entity slots ---

// The asset kind a handle field names.
handle_kind :: (field: Field) -> Asset_Kind {
    if field.type == cast(*Type_Info) Material_Handle return .MATERIAL;
    if field.type == cast(*Type_Info) Texture_Handle return .TEXTURE;
    if field.type == cast(*Type_Info) Audio_Handle return .AUDIO;
    return .MESH;
}

// The drag payload kind of an asset kind: "asset/mesh", "asset/material", "asset/texture", ...
asset_payload_kind :: (kind: Asset_Kind) -> string {
    if #complete kind == {
        case .MATERIAL; return "asset/material";
        case .TEXTURE; return "asset/texture";
        case .AUDIO; return "asset/audio";
        case .PREFAB; return "asset/prefab";
        case .MESH; return "asset/mesh";
    }
}

// The icon and tint of an asset kind.
asset_icon :: (kind: Asset_Kind) -> Icon, Color {
    if #complete kind == {
        case .MATERIAL; return .MATERIAL, TINT_MESH;
        case .TEXTURE; return .IMAGE, TINT_MESH;
        case .AUDIO; return .WAVEFORM, TINT_AUDIO;
        case .PREFAB; return .PREFAB, TINT_PREFAB;
        case .MESH; return .MESH, TINT_MESH;
    }
}

// Whether the asset exists, and its name.
asset_name :: (game: *Game, kind: Asset_Kind, index: u32, generation: u32) -> string, bool {
    check :: (pool: *Pool($T), index: u32, generation: u32) -> string, bool #expand {
        handle := Handle(T).{ index, generation };
        if !get(pool, handle) return "", false;

        name := name_of(pool, handle);
        return ifx name.count then name else tprint("#%", index), true;
    }

    if #complete kind == {
        case .MESH; return check(*game.assets.meshes, index, generation);
        case .MATERIAL; return check(*game.assets.materials, index, generation);
        case .TEXTURE; return check(*game.assets.textures, index, generation);
        case .AUDIO; return check(*game.assets.clips, index, generation);
        case .PREFAB; return check(*game.assets.prefabs, index, generation);
    }
}

// What an asset or entity slot holds.
Slot_Value :: struct {
    valid: bool;
    name: string;
    index: u32;
    generation: u32;
    mixed: bool;
}

Slot_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    asset: bool; // else an entity
    kind: Asset_Kind;
    component: s32 = -1; // a `Component_Handle` slot: the component type the entity must have
    popup: Popup;
    node: *Node;
}

// What the slot takes by drop.
slot_rule :: (w: *Slot_Widget) -> Slot_Rule {
    return .{ asset = w.asset, kind = w.kind, component = w.component };
}

// The slot's value now.
slot_value :: (w: *Slot_Widget) -> Slot_Value {
    value: Slot_Value;

    base := target_base(w.ed.game, w.target);

    if !base return value;

    // Handles and entities are both an index and a generation.
    raw := (cast(*[2] u32) (base + w.field.offset)).*;

    value.index = raw[0];
    value.generation = raw[1];
    value.mixed = field_is_mixed(w.ed, w.target, w.field);

    if w.asset {
        value.name, value.valid = asset_name(w.ed.game, w.kind, raw[0], raw[1]);
    } else {
        e := Entity.{ index = raw[0], generation = raw[1] };
        value.valid = is_valid(e) && alive(*w.ed.game.world, e);
        if value.valid value.name = ifx name_of(*w.ed.game.world, e).count then name_of(*w.ed.game.world, e) else tprint("Entity #%", e.index);
        if value.valid && w.component >= 0 value.name = tprint("% (%)", value.name, component_registry[w.component].name);
    }

    return value;
}

slot_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Slot_Widget) node.paint_data;

    get(w.ed.values_signal);
    t := theme();

    value := slot_value(w);
    interaction := interaction_of(node);
    r := node.rect;

    draw_input_box(ui, r, interaction.hover_t, ifx is_open(w.popup) then 1.0 else 0.0);

    tile := UI_Rect.{ r.x + 3, r.y + 3, r.h - 6, r.h - 6 };
    icon_kind: Icon;
    tint: Color;

    if w.asset {
        icon_kind, tint = asset_icon(w.kind);
    } else {
        icon_kind = .EMPTY;
        tint = .{};
        if value.valid icon_kind, tint = entity_icon(w.ed.game, Entity.{ index = value.index, generation = value.generation });
    }

    drawn := false;

    if w.asset && value.valid {
        thumb := thumbnail_for(w.ed, w.kind, value.index, value.generation);

        if thumb && thumb.ready {
            draw_image(ui, tile, thumb.image, thumb.serial);
            draw_rect(ui, tile, .{}, 3, 1, faded(t.outline, 0.9));
            drawn = true;
        }
    }

    if !drawn draw_icon_tile(ui, tile, icon_kind, ifx value.valid then tint else faded(t.text_muted, 0.7));

    text := ifx value.mixed then "—" else ifx value.valid then value.name else tprint("None (%)", pretty_name(w.field.label));
    right := r.x + r.w - 24;

    draw_text_in(ui, .{ r.x, r.y, right - r.x, r.h }, tile.x + tile.w + 8, text, control_text(!value.valid || value.mixed));

    picker := UI_Rect.{ r.x + r.w - 22, r.y + 3, 18, r.h - 6 };

    draw_icon(ui, .SEARCH, inset(picker, 2), ifx interaction.hovered then t.text else t.text_muted);
}

slot_assign :: (w: *Slot_Widget, index: u32, generation: u32) {
    raw := u32.[index, generation];
    edit_all(w.ed, w.target, w.field, bytes_of(*raw));
}

slot_open :: (w: *Slot_Widget) {
    if is_open(w.popup) {
        close_popup(w.popup);
        return;
    }

    if w.asset w.popup = open_asset_picker(w.ed, w.node.rect, w.kind, w.target, w.field);
    else w.popup = open_entity_picker(w.ed, w.node.rect, w.target, w.field);
}

// A drop onto the slot: an asset of the slot's kind, or an entity (one with the component, for a
// component reference). The payload's id is the generation in the high 32 bits and the index in
// the low 32. A drop the slot would refuse (see `slot_takes`) does nothing.
slot_drop :: (w: *Slot_Widget, payload: *Drag_Payload, info: Drop_Info) {
    if !slot_takes(w.ed.game, slot_rule(w), payload) return;

    slot_assign(w, cast(u32) (payload.id & 0xFFFF_FFFF), cast(u32) (payload.id >> 32));
}

// Whether the slot would take the payload being dragged over it: the drop is refused (and shown
// so) for an entity without the component, or an asset that is gone.
slot_can_drop :: (w: *Slot_Widget, payload: *Drag_Payload) -> bool {
    return slot_takes(w.ed.game, slot_rule(w), payload);
}

// Right-click menu of a slot: clear it.
slot_menu :: (w: *Slot_Widget) {
    items: [..] Menu_Entry;
    items.allocator = temp;
    array_add(*items, .{ label = "Clear", icon = .CLOSE, on_select = handler(w, (w: *Slot_Widget) {
        slot_assign(w, 0, 0);
    }) });
    array_add(*items, .{ label = "Choose…", icon = .SEARCH, on_select = handler(w, slot_open) });

    context_menu(w.ed.ui, items);
}

slot_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    w := cast(*Slot_Widget) data;
    if event.kind == .MOUSE_DOWN && event.button == .RIGHT slot_menu(w);
}

// A slot over an asset handle field: the asset's picture (or type icon) and name, a picker that
// opens a searchable list, and drops of the matching "asset/..." payload.
handle_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    slot_widget(ed, target, field, true);
}

// A slot over an entity field: takes "entity" drops from the hierarchy. Over a `Component_Handle`
// field it takes only entities that have the component.
entity_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    slot_widget(ed, target, field, false);
}

slot_widget :: (ed: *Editor, target: Edit_Target, field: Field, asset: bool) {
    w := scoped_new(Slot_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.asset = asset;
    if asset w.kind = handle_kind(field);
    if field.kind == .COMPONENT w.component = field.component;

    on_cleanup(w, (w: *Slot_Widget) {
        close_popup(w.popup);
    });

    node := widget(.LEAF, .CUSTOM, .{ grow = 1, height = 26, min_width = 80 });
    node.pointer = true;
    node.focusable = true;
    node.all_buttons = true;
    node.paint = slot_paint;
    node.paint_data = w;
    node.on_click = handler(w, slot_open);
    node.on_input = .{ slot_input, w };
    set_label(node, field.label);
    tip := ifx asset then tprint("Drop a % here, or click to choose", pretty_name(field.label)) else ifx w.component >= 0 then tprint("Drop an entity with a % here, or click to choose", component_registry[w.component].name) else "Drop an entity here, or click to choose";

    tooltip(node, tip);
    drop_target(node, ifx asset then asset_payload_kind(w.kind) else "entity", drop_handler(w, slot_drop), can_drop = drop_check(w, slot_can_drop));
    w.node = node;
}

// --- Field rows ---

LABEL_SHARE :: 0.38;

Label_Data :: struct {
    text: string;
    indent: float;
}

label_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Label_Data) node.paint_data;
    draw_text_in(ui, node.rect, node.rect.x + data.indent, data.text, small_text(theme().text_muted));
}

// A name with its case and underscores ignored, to tell whether two names say the same thing.
plain_name :: (name: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for name {
        if it == #char "_" || it == #char " " || it == #char "." continue;
        c := ifx it >= #char "A" && it <= #char "Z" then it + 32 else it;
        append(*builder, string.{ 1, *c });
    }

    return builder_to_string(*builder,, temp);
}

// The tooltip of a field's label: the label, the member's name
// when that says more than the label does, and the range of a slider.
//
// ```jai
// field := Field.{ name = "stats.health", label = "health", has_range = true, low = 0, high = 4 };
// assert(field_tip(field) == "Health\nstats.health\nRange: 0 to 4");
// ```
field_tip :: (field: Field) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    label := pretty_name(field.label);

    append(*builder, label);

    if plain_name(field.name) != plain_name(label) print_to_builder(*builder, "\n%", field.name);

    if field.has_range {
        integer := field.kind == .INT;
        print_to_builder(*builder, "\nRange: % to %", format_number(field.low, integer), format_number(field.high, integer));
    }

    return builder_to_string(*builder,, temp);
}

// A label that takes its share of a row and cuts its text to fit, with `field_tip` as its tooltip.
field_label :: (field: Field) -> *Node {
    data := scoped_new(Label_Data);
    data.text = pretty_name(field.label);
    data.indent = field.depth * 10.0;

    node := widget(.LEAF, .CUSTOM, .{ grow = LABEL_SHARE, width = 1, height = ROW_HEIGHT });
    node.pointer = true;
    node.paint = label_paint;
    node.paint_data = data;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        return .{ 0, ROW_HEIGHT };
    };

    set_label(node, tprint("% label", field.name));
    tooltip(node, field_tip(field));

    return node;
}

// One labelled row for a field, with the control its kind needs.
field_row :: (ed: *Editor, target: Edit_Target, field: Field) {
    if field.kind == .HEADER {
        for row(.{ padding_y = 4, align = .CENTER }) {
            label(pretty_name(field.label), .{ muted = true, padding = 0, size = theme().font_size - 1 });
        }

        return;
    }

    for row(.{ gap = 8, align = .CENTER, min_height = ROW_HEIGHT }) {
        label_node := field_label(field);

        for row(.{ grow = 1 - LABEL_SHARE, width = 1, align = .CENTER }) {
            if field.kind == {
                case .BOOL; toggle_widget(ed, target, field);
                case .INT; #through;
                case .FLOAT; number_widget(ed, target, field);
                case .ENUM; enum_widget(ed, target, field);
                case .FLAGS; flags_widget(ed, target, field);
                case .VECTOR2; #through;
                case .VECTOR3; #through;
                case .VECTOR4; #through;
                case .QUATERNION; vector_widget(ed, target, field);
                case .COLOR; color_widget(ed, target, field);
                case .STRING; string_widget(ed, target, field, label_node);
                case .ENTITY; #through;
                case .COMPONENT; entity_widget(ed, target, field);
                case .HANDLE; handle_widget(ed, target, field);
                case .FONT; font_widget(ed, target, field);
                case; label(ifx target_base(ed.game, target) != null then field_text(ed.game, field, target_base(ed.game, target)) else "", .{ muted = true });
            }
        }
    }
}

// Rows for every field of a struct.
struct_editor :: (ed: *Editor, target: Edit_Target, fields: [] Field) {
    for column(.{ gap = 4 }) {
        for fields field_row(ed, target, it);
    }
}
