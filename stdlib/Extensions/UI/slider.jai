// A slider: drag a round handle along a slim track to pick a number in a range.

// Options for `slider`.
//
// ```jai
// options := Slider_Options.{ min = 0, max = 10, step = 1 };
// assert(options.width == 0);
// ```
Slider_Options :: struct {
    min: float;
    max: float = 1;
    step: float; // values snap to a multiple of this from `min`; 0 is continuous
    width: float; // points; 0 is 160
    on_change: Handler;
}

// A horizontal slider on `value`. Dragging, clicking the track and the arrow, Home and End keys set
// the signal, always inside `min` to `max`.
//
// - value: the signal it reads and writes.
// - options: range, step and width.
//
// ```jai
// ui := headless();
// defer free(*ui);
// Page :: struct {
//     volume: *Signal(float);
// }
// page: Page;
// mount(*ui, *page, (p: *Page) {
//     p.volume = signal(0.0);
//     slider(p.volume, .{ min = 0, max = 100 });
// });
// frame(*ui);
// node := find_role(*ui, .SLIDER);
// click_at(*ui, node.rect.x + node.rect.w - 1, node.rect.y + 5);
// frame(*ui);
// assert(peek(page.volume) == 100);
// ```
slider :: (value: *Signal(float), options: Slider_Options = .{}) -> *Node {
    node := widget(.LEAF, .SLIDER, .{});
    node.pointer = true;
    node.focusable = true;
    node.animated = true;
    node.cursor = .HAND;

    data := scoped_new(Slider_Data);
    data.value = value;
    data.options = options;
    if data.options.max <= data.options.min data.options.max = data.options.min + 1;

    node.paint_data = data;
    node.paint = slider_paint;
    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        data := cast(*Slider_Data) node.paint_data;
        return .{ ifx data.options.width > 0 then data.options.width else 160, theme().control_size };
    };

    node.on_input = .{ slider_input, data };

    bind(node, data, (data: *Slider_Data, node: *Node) {
        set_value(node, tprint("%", get(data.value)));
    });

    return node;
}

#scope_module

Slider_Data :: struct {
    value: *Signal(float);
    options: Slider_Options;
}

HANDLE_RADIUS :: 7.0;

// The part of the node the handle travels along.
slider_track :: (node: *Node) -> UI_Rect {
    r := node.rect;
    return .{ r.x + HANDLE_RADIUS, r.y, max(r.w - 2 * HANDLE_RADIUS, 1), r.h };
}

slider_fraction :: (data: *Slider_Data) -> float {
    o := data.options;
    return clamp((get(data.value) - o.min) / (o.max - o.min), 0, 1);
}

slider_set :: (data: *Slider_Data, v: float) {
    o := data.options;

    v = clamp(v, o.min, o.max);

    if o.step > 0 {
        v = o.min + floor((v - o.min) / o.step + 0.5) * o.step;
        v = clamp(v, o.min, o.max);
    }

    // jailint: allow(float_equality): only a write of a different number should notify
    if v == peek(data.value) return;

    set(data.value, v);
    if o.on_change.proc o.on_change.proc(o.on_change.data);
}

slider_input :: (raw: *void, ui: *UI_State, node: *Node, event: Input_Event) {
    data := cast(*Slider_Data) raw;
    o := data.options;

    if event.kind == .MOUSE_DOWN || event.kind == .MOUSE_MOVE {
        track := slider_track(node);
        t := clamp((ui.input.mouse_x - track.x) / track.w, 0, 1);
        slider_set(data, o.min + t * (o.max - o.min));
        return;
    }

    if event.kind != .KEY return;

    big := (o.max - o.min) / 10;
    small := ifx o.step > 0 then o.step else (o.max - o.min) / 100;
    now := peek(data.value);

    if event.key == {
        case .ARROW_LEFT; slider_set(data, now - small);
        case .ARROW_DOWN; slider_set(data, now - small);
        case .ARROW_RIGHT; slider_set(data, now + small);
        case .ARROW_UP; slider_set(data, now + small);
        case .PAGE_DOWN; slider_set(data, now - big);
        case .PAGE_UP; slider_set(data, now + big);
        case .HOME; slider_set(data, o.min);
        case .END; slider_set(data, o.max);
        case; // other keys leave the value alone
    }
}

// A slim rounded track in the input fill, the accent up to the value, and a small round handle
// with a soft shadow that grows a little under the pointer.
slider_paint :: (ui: *UI_State, node: *Node) {
    t := theme();
    data := cast(*Slider_Data) node.paint_data;
    r := node.rect;
    interaction := interaction_of(node);
    track := slider_track(node);
    hover := max(interaction.hover_t, interaction.press_t);

    height := 4.0;
    y := r.y + floor((r.h - height) / 2);
    bar := UI_Rect.{ track.x - height / 2, y, track.w + height, height };

    draw_rect(ui, bar, mix_color(input_fill(t), t.text, 0.10 + 0.04 * hover), height / 2);

    x := track.x + track.w * slider_fraction(data);
    fill := UI_Rect.{ bar.x, bar.y, x - bar.x, height };

    draw_rect(ui, fill, with_alpha(t.accent, 0.75 + 0.15 * hover), height / 2);

    center := Vec2.{ x, r.y + r.h / 2 };
    radius := HANDLE_RADIUS - 1.5 + 1 * hover;

    draw_shadow(ui, .{ center.x - radius, center.y - radius, radius * 2, radius * 2 }, radius, 4, with_alpha(t.shadow, t.shadow.a * 0.8), 0, 1);
    draw_circle(ui, center, radius, mix_color(t.accent, t.accent_text, 0.06 * interaction.press_t));

    if interaction.focus_visible {
        draw_circle_outline(ui, center, radius + 3, 1.5, with_alpha(t.accent, 0.6 * interaction.focus_t));
    }
}
