// A colour picker: a saturation and value square, a hue bar, an alpha bar, a hex field and one
// field per channel. `color_picker` builds it inline; `color_picker_popup` opens it against a
// swatch. It edits a `Signal(Color)`: it shows the signal's colour, sets it when the user changes
// it, and follows it when the app changes it (undo, say).

// Options for `color_picker` and `color_picker_popup`.
//
// ```jai
// options := Color_Picker_Options.{ alpha = false };
// assert(!options.alpha);
// ```
Color_Picker_Options :: struct {
    alpha: bool = true; // show the alpha bar and field
    width: float = 216; // the picker's width in points
    on_change: Handler; // runs after the user changed the colour; the signal holds the new one
}

// A colour from hue, saturation and value, which are measured on the encoded sRGB values as in
// every colour picker.
//
// - hue: 0 to 1, around the colour wheel from red.
// - saturation: 0 (grey) to 1.
// - value: 0 (black) to 1.
// - alpha: 0 to 1.
//
// ```jai
// red := hsv_to_color(0, 1, 1);
// assert(red == rgb(255, 0, 0));
// ```
hsv_to_color :: (hue: float, saturation: float, value: float, alpha: float = 1) -> Color {
    h := (hue - floor(hue)) * 6;
    sector := cast(int) h;
    f := h - sector;
    p := value * (1 - saturation);
    q := value * (1 - saturation * f);
    u := value * (1 - saturation * (1 - f));

    decoded :: (r: float, g: float, b: float) -> Color #expand {
        return .{ srgb_decode(r), srgb_decode(g), srgb_decode(b), alpha };
    }

    if sector == {
        case 0; return decoded(value, u, p);
        case 1; return decoded(q, value, p);
        case 2; return decoded(p, value, u);
        case 3; return decoded(p, q, value);
        case 4; return decoded(u, p, value);
    }

    return decoded(value, p, q);
}

// The hue, saturation and value of a colour, each 0 to 1, measured on its encoded sRGB values. The
// hue of a grey is 0.
//
// ```jai
// h, s, v := color_to_hsv(.{ 0, 1, 0, 1 });
// assert(h > 0.33 && h < 0.34 && s == 1 && v == 1);
// ```
color_to_hsv :: (color: Color) -> hue: float, saturation: float, value: float {
    r := srgb_encode(color.r);
    g := srgb_encode(color.g);
    b := srgb_encode(color.b);
    high := max(r, max(g, b));
    low := min(r, min(g, b));
    delta := high - low;

    hue := 0.0;

    if delta > 0.00001 {
        // The hue is measured from whichever channel is highest.
        if r >= g && r >= b {
            hue = (g - b) / delta;
            if hue < 0 hue += 6;
        } else if g >= b {
            hue = (b - r) / delta + 2;
        } else {
            hue = (r - g) / delta + 4;
        }

        hue /= 6;
    }

    return hue, ifx high > 0 then delta / high else 0, high;
}

// A colour from `#RRGGBB`, `#RRGGBBAA` or the same without the `#`. Returns false for anything else.
//
// ```jai
// c, ok := parse_hex_color("#FF8000");
// assert(ok && c == rgb(255, 128, 0));
// _, bad := parse_hex_color("#12");
// assert(!bad);
// ```
parse_hex_color :: (text: string) -> Color, bool {
    digits := text;
    if digits.count && digits[0] == #char "#" digits = advance(digits);
    if digits.count != 6 && digits.count != 8 return .{}, false;

    bytes, ok := from_hex(digits);

    if !ok return .{}, false;

    return to_linear(bytes), true;
}

// Draw a checkerboard, the backdrop that shows a colour's transparency.
//
// - ui: the UI whose display list gets the squares.
// - rect: the area, in points.
// - cell: the size of one square.
// - radius: corner radius of the area.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_checkerboard(*ui, .{ 0, 0, 16, 16 }, 4);
// assert(ui.draw.cmds.count > 1);
// ```
draw_checkerboard :: (ui: *UI_State, rect: UI_Rect, cell: float = 4, radius: float = 0) {
    if rect.w <= 0 || rect.h <= 0 return;

    draw_rect(ui, rect, rgb(200, 200, 200), radius);

    // The squares stay inside the rectangle; a rounded corner shows its dark squares a hair
    // outside the curve, so they are drawn inset by the radius' share.
    inner := ifx radius > 0 then inset(rect, radius * 0.3) else rect;

    y := inner.y;
    row := 0;

    while y < inner.y + inner.h {
        x := inner.x;
        column := 0;

        while x < inner.x + inner.w {
            if (row + column) % 2 == 1 {
                square := UI_Rect.{ x, y, min(cell, inner.x + inner.w - x), min(cell, inner.y + inner.h - y) };
                draw_rect(ui, square, rgb(150, 150, 150));
            }

            x += cell;
            column += 1;
        }

        y += cell;
        row += 1;
    }
}

// Opens the picker in a popup below `anchor` (a swatch's `rect`).
//
// - ui: the UI to open it in.
// - anchor: the rectangle it hangs from, in points.
// - value: the colour being edited. It must outlive the popup.
// - options: whether there is alpha, and the change handler.
// - on_close: runs once when the popup closes.
//
// ```jai
// ui := headless(.{ width = 400, height = 400 });
// defer free(*ui);
// frame(*ui);
// Probe :: struct {
//     color: *Signal(Color);
// }
// probe: Probe;
// mount(*ui, *probe, (p: *Probe) {
//     p.color = signal(rgb(255, 0, 0));
// });
// frame(*ui);
// picker := color_picker_popup(*ui, .{ 10, 10, 40, 20 }, probe.color);
// frame(*ui);
// assert(is_open(picker));
// close_popup(picker);
// ```
color_picker_popup :: (ui: *UI_State, anchor: UI_Rect, value: *Signal(Color), options: Color_Picker_Options = .{}, on_close: Handler = .{}) -> Popup {
    request := Picker_Request.{ value, options };

    return popup(ui, anchor, *request, (request: *Picker_Request) {
        color_picker(request.value, request.options);
    }, .{ on_close = on_close, style = .{ padding = 10, radius = 8 } });
}

// A colour picker, built where it is called.
//
// - value: the colour being edited.
// - options: whether there is alpha, and the change handler.
//
// ```jai
// ui := headless(.{ width = 300, height = 300 });
// defer free(*ui);
// Probe :: struct {
//     color: *Signal(Color);
// }
// probe: Probe;
// mount(*ui, *probe, (p: *Probe) {
//     p.color = signal(rgb(255, 0, 0));
//     color_picker(p.color);
// });
// frame(*ui);
// assert(find_role(*ui, .TEXT_FIELD).value == "#FF0000");
// ```
color_picker :: (value: *Signal(Color), options: Color_Picker_Options = .{}) -> *Node {
    t := theme();
    p := scoped_new(Picker);
    p.value = value;
    p.options = options;

    start := peek(value);

    p.hue, p.saturation, p.brightness = color_to_hsv(start);
    p.alpha = start.a;
    p.emitted = start;

    for *p.edits it.single_line = true;

    on_cleanup(p, (p: *Picker) {
        for *p.edits free(it);
    });

    root := begin_container(.VERTICAL, .GROUP, .{ gap = 8, width = options.width });

    defer end_container(context.ui);

    _ := picker_surface(p, .SQUARE, options.width, 132);
    _ := picker_surface(p, .HUE, options.width, 12);

    if options.alpha picker_surface(p, .ALPHA, options.width, 12);

    for row(.{ gap = 6, align = .CENTER }) {
        swatch := widget(.LEAF, .CUSTOM, .{ width = 26, height = 22 });
        swatch.paint = picker_preview_paint;
        swatch.paint_data = p;

        p.fields[0] = text_field(*p.edits[0], .{ grow = 1, on_submit = handler(p, picker_hex_submit), font = .MONO });
        set_label(p.fields[0], "Hex");
    }

    for row(.{ gap = 4 }) {
        names := string.["R", "G", "B", "A"];
        count := ifx options.alpha then 4 else 3;

        for 0..count - 1 {
            for column(.{ grow = 1, gap = 2 }) {
                p.fields[1 + it] = text_field(*p.edits[1 + it], .{ grow = 1, on_submit = handler(p, picker_channel_submit) });
                set_label(p.fields[1 + it], names[it]);
                label(names[it], .{ muted = true, size = t.font_size - 2 });
            }
        }
    }

    effect(p, picker_follow);

    return root;
}

#scope_module

PICKER_FIELDS :: 5; // hex, R, G, B, A

Picker_Request :: struct {
    value: *Signal(Color);
    options: Color_Picker_Options;
}

Picker_Part :: enum u8 {
    SQUARE; // saturation across, value up
    HUE;
    ALPHA;
}

Picker :: struct {
    value: *Signal(Color);
    options: Color_Picker_Options;
    hue: float; // kept apart from the colour so a grey does not forget its hue
    saturation: float;
    brightness: float;
    alpha: float;
    emitted: Color; // what the picker last wrote, to tell a change of its own from the app's
    edits: [PICKER_FIELDS] Text_Edit;
    fields: [PICKER_FIELDS] *Node;
}

Picker_Surface :: struct {
    p: *Picker;
    part: Picker_Part;
}

// The colour the picker's state means.
picker_color :: (p: *Picker) -> Color {
    return hsv_to_color(p.hue, p.saturation, p.brightness, p.alpha);
}

// Writes the picker's colour to the signal and tells the app.
picker_emit :: (p: *Picker) {
    c := picker_color(p);
    p.emitted = c;
    set(p.value, c);

    if p.options.on_change.proc p.options.on_change.proc(p.options.on_change.data);
}

// Follows the signal when the app changed it, and shows the colour in the fields.
picker_follow :: (p: *Picker) {
    c := get(p.value);

    if c != p.emitted {
        h, s, v := color_to_hsv(c);

        // A grey or a black has no hue of its own: keep the one the user chose.
        if s > 0.0001 && v > 0.0001 p.hue = h;

        p.saturation = s;
        p.brightness = v;
        p.alpha = c.a;
        p.emitted = c;
    }

    picker_fill(p, c, keep_focused = true);
}

// Writes `c` into the fields. The one being typed in is left alone while `keep_focused` is set.
picker_fill :: (p: *Picker, c: Color, keep_focused: bool) {
    texts: [PICKER_FIELDS] string;
    texts[0] = ifx p.options.alpha then color_hex(c) else string.{ 7, color_hex(with_alpha(c, 1)).data };
    bytes := to_srgba8(c);

    texts[1] = tprint("%", bytes.r);
    texts[2] = tprint("%", bytes.g);
    texts[3] = tprint("%", bytes.b);
    texts[4] = tprint("%", bytes.a);

    for 0..PICKER_FIELDS - 1 {
        if keep_focused && p.fields[it] && context.ui.focus == p.fields[it] continue;
        if contents(*p.edits[it]) != texts[it] set_contents(*p.edits[it], texts[it]);
    }
}

picker_hex_submit :: (p: *Picker) {
    c, ok := parse_hex_color(contents(*p.edits[0]));
    if !ok {
        picker_fill(p, peek(p.value), keep_focused = false);
        return;
    }

    // Six digits leave the alpha alone.
    typed := contents(*p.edits[0]);
    if typed.count && typed[0] == #char "#" typed = advance(typed);
    if typed.count == 6 || !p.options.alpha c.a = p.alpha;

    picker_set(p, c);
    picker_fill(p, peek(p.value), keep_focused = false);
}

picker_channel_submit :: (p: *Picker) {
    c := picker_color(p);
    lanes := ifx p.options.alpha then 4 else 3;

    for 0..lanes - 1 {
        n, ok := string_to_int(contents(*p.edits[1 + it]));
        if !ok continue;

        byte := cast(u8) clamp(n, 0, 255);

        // The fields show bytes: sRGB-encoded colour, plain alpha.
        if it == 3 c.a = byte / 255.0;
        else (cast(*float) *c)[it] = srgb_decode_u8(byte);
    }

    // Text that is no number changes nothing, and is no change to report.
    if c != picker_color(p) picker_set(p, c);

    picker_fill(p, peek(p.value), keep_focused = false);
}

// Takes a colour typed in, keeping the hue when the colour has none.
picker_set :: (p: *Picker, c: Color) {
    h, s, v := color_to_hsv(c);
    if s > 0.0001 && v > 0.0001 p.hue = h;

    p.saturation = s;
    p.brightness = v;
    p.alpha = c.a;
    picker_emit(p);
}

picker_preview_paint :: (ui: *UI_State, node: *Node) {
    p := cast(*Picker) node.paint_data;
    t := theme();
    c := get(p.value);

    draw_checkerboard(ui, node.rect, 4, t.radius_small);
    draw_rect(ui, node.rect, c, t.radius_small, 1, with_alpha(t.outline, 0.8));
}

// A pointer position as the part's values.
picker_drag :: (p: *Picker, part: Picker_Part, rect: UI_Rect, x: float, y: float) {
    fx := clamp((x - rect.x) / max(rect.w, 1), 0, 1);
    fy := clamp((y - rect.y) / max(rect.h, 1), 0, 1);

    if part == {
        case .SQUARE;
            p.saturation = fx;
            p.brightness = 1 - fy;
        case .HUE;
            p.hue = min(fx, 0.9999);
        case .ALPHA;
            p.alpha = fx;
    }

    picker_emit(p);
}

picker_input :: (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    s := cast(*Picker_Surface) data;

    if event.kind == .MOUSE_DOWN && event.button != .LEFT return;

    if event.kind == .MOUSE_DOWN || (event.kind == .MOUSE_MOVE && ui.input.mouse_down) {
        picker_drag(s.p, s.part, node.rect, ui.input.mouse_x, ui.input.mouse_y);
    }
}

picker_paint :: (ui: *UI_State, node: *Node) {
    s := cast(*Picker_Surface) node.paint_data;
    p := s.p;
    t := theme();
    r := node.rect;

    // The value is read so the paint repeats when the app changes the colour.
    get(p.value);

    full := hsv_to_color(p.hue, 1, 1);
    handle_x := r.x;
    handle_y := r.y + r.h / 2;

    if s.part == {
        case .SQUARE;
            draw_rect_gradient(ui, r, rgb(255, 255, 255), full, -PI / 2, 4);
            draw_rect_gradient(ui, r, .{ 0, 0, 0, 0 }, .{ 0, 0, 0, 1 }, 0, 4);
            draw_rect(ui, r, .{}, 4, 1, with_alpha(t.outline, 0.8));
            handle_x = r.x + r.w * p.saturation;
            handle_y = r.y + r.h * (1 - p.brightness);

        case .HUE;
            step := r.w / 6;

            for 0..5 {
                from := hsv_to_color(it / 6.0, 1, 1);
                to := hsv_to_color((it + 1) / 6.0, 1, 1);
                piece := UI_Rect.{ r.x + step * it, r.y, step + 0.5, r.h };

                draw_rect_gradient(ui, piece, from, to, -PI / 2, 0);
            }

            draw_rect(ui, r, .{}, r.h / 2, 1, with_alpha(t.outline, 0.8));
            handle_x = r.x + r.w * p.hue;

        case .ALPHA;
            c := picker_color(p);

            draw_checkerboard(ui, r, 4, r.h / 2);
            draw_rect_gradient(ui, r, with_alpha(c, 0), with_alpha(c, 1), -PI / 2, r.h / 2);
            draw_rect(ui, r, .{}, r.h / 2, 1, with_alpha(t.outline, 0.8));
            handle_x = r.x + r.w * p.alpha;
    }

    // The handle: a ring with a dark edge, so it shows on any colour.
    radius := ifx s.part == .SQUARE then 5.5 else r.h / 2 + 1;
    edge := radius + 1;

    handle_x = clamp(handle_x, r.x + min(edge, r.w / 2), r.x + r.w - min(edge, r.w / 2));
    handle_y = clamp(handle_y, r.y, r.y + r.h);

    draw_circle(ui, .{ handle_x, handle_y }, radius + 1, with_alpha(rgb(0, 0, 0), 0.45));
    draw_circle(ui, .{ handle_x, handle_y }, radius, rgb(255, 255, 255));
    draw_circle(ui, .{ handle_x, handle_y }, radius - 1.5, ifx s.part == .SQUARE then picker_color(p) else picker_part_color(p, s.part));
}

// The colour a hue or alpha handle shows in its middle.
picker_part_color :: (p: *Picker, part: Picker_Part) -> Color {
    if part == .HUE return hsv_to_color(p.hue, 1, 1);
    return with_alpha(picker_color(p), p.alpha);
}

picker_surface :: (p: *Picker, part: Picker_Part, width: float, height: float) -> *Node {
    s := scoped_new(Picker_Surface);
    s.p = p;
    s.part = part;

    node := widget(.LEAF, .CUSTOM, .{ width = width, height = height });
    node.pointer = true;
    node.paint = picker_paint;
    node.paint_data = s;
    node.on_input = .{ picker_input, s };
    set_label(node, ifx part == .SQUARE then "Saturation and value" else ifx part == .HUE then "Hue" else "Alpha");

    return node;
}
