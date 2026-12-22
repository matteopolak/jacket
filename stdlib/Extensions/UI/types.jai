// Geometry, colour and style types shared by the whole library. Everything is in logical points;
// the renderer multiplies by the window's content scale.

// An axis-aligned rectangle: `x`, `y` is the top left corner.
//
// ```jai
// r := UI_Rect.{ x = 10, y = 20, w = 100, h = 50 };
// assert(contains(r, 10, 20));
// assert(!contains(r, 110, 20));
// ```
UI_Rect :: struct {
    x: float;
    y: float;
    w: float;
    h: float;
}

// The library's colour: `Color` from `Extensions/Color`, linear light with straight (not
// premultiplied) alpha. The renderer encodes it for the window. Make one from sRGB bytes with
// `rgb`, or from a hex code with `to_linear(hex(0xRRGGBBAA))` after `#import "Extensions/Color"`.
//
// ```jai
// red: Color = .{ 1, 0, 0, 1 };
// assert(red == rgb(255, 0, 0));
// ```
Color :: Linear_Rgba;

// A colour from sRGB bytes, as image files, hex codes and colour pickers give them.
//
// - r: red, 0 to 255.
// - g: green, 0 to 255.
// - b: blue, 0 to 255.
// - a: alpha, 0 (clear) to 255 (opaque).
//
// ```jai
// c := rgb(255, 128, 0);
// assert(c.r == 1 && c.g < 0.22 && c.a == 1); // the byte 128 is about a fifth of the light
// faded := rgb(255, 128, 0, 0);
// assert(faded.a == 0);
// ```
rgb :: (r: int, g: int, b: int, a: int = 255) -> Color {
    return to_linear(Srgba8.{ cast(u8) clamp(r, 0, 255), cast(u8) clamp(g, 0, 255), cast(u8) clamp(b, 0, 255), cast(u8) clamp(a, 0, 255) });
}

// `color` with its alpha replaced.
//
// - color: the colour to start from.
// - alpha: the new alpha, 0 to 1.
//
// ```jai
// solid := rgb(10, 20, 30);
// assert(with_alpha(solid, 0.25).a == 0.25);
// ```
with_alpha :: (color: Color, alpha: float) -> Color {
    return .{ color.r, color.g, color.b, alpha };
}

// Whether the point lies inside `rect`.
//
// - rect: the rectangle. Its left and top edges count as inside, its right and bottom edges do not.
// - x: the point's horizontal position.
// - y: the point's vertical position.
//
// ```jai
// r := UI_Rect.{ 0, 0, 10, 10 };
// assert(contains(r, 0, 0));
// assert(!contains(r, 10, 10));
// ```
contains :: (rect: UI_Rect, x: float, y: float) -> bool {
    return x >= rect.x && y >= rect.y && x < rect.x + rect.w && y < rect.y + rect.h;
}

// The overlap of two rectangles (zero-sized when they do not touch).
//
// - a: the first rectangle.
// - b: the second rectangle.
//
// ```jai
// overlap := intersect(.{ 0, 0, 10, 10 }, .{ 5, 5, 10, 10 });
// assert(overlap.x == 5 && overlap.w == 5 && overlap.h == 5);
// assert(intersect(.{ 0, 0, 1, 1 }, .{ 5, 5, 1, 1 }).w == 0);
// ```
intersect :: (a: UI_Rect, b: UI_Rect) -> UI_Rect {
    x0 := max(a.x, b.x);
    y0 := max(a.y, b.y);
    x1 := min(a.x + a.w, b.x + b.w);
    y1 := min(a.y + a.h, b.y + b.h);

    return .{ x0, y0, max(x1 - x0, 0), max(y1 - y0, 0) };
}

// `rect` shrunk by `amount` on every side.
//
// - rect: the rectangle to shrink.
// - amount: how far to move each edge in. The size stops at zero instead of going negative.
//
// ```jai
// r := inset(.{ 0, 0, 100, 40 }, 10);
// assert(r.x == 10 && r.w == 80 && r.h == 20);
// ```
inset :: (rect: UI_Rect, amount: float) -> UI_Rect {
    return .{ rect.x + amount, rect.y + amount, max(rect.w - 2 * amount, 0), max(rect.h - 2 * amount, 0) };
}

// Which way a container lays out its children.
//
// ```jai
// axis := Layout_Axis.HORIZONTAL;
// assert(axis != .VERTICAL);
// ```
Layout_Axis :: enum u8 {
    VERTICAL; // a column
    HORIZONTAL; // a row
    STACK; // children overlap, each placed in the container's rectangle
}

// How a container places children across its axis.
//
// ```jai
// style := Node_Style.{ align = .CENTER };
// assert(style.align == .CENTER);
// ```
Layout_Align :: enum u8 {
    STRETCH; // fill the container
    START;
    CENTER;
    END;
}

// How a container places children along its axis when none of them grow.
//
// ```jai
// style := Node_Style.{ justify = .SPACE_BETWEEN };
// assert(style.justify == .SPACE_BETWEEN);
// ```
Layout_Justify :: enum u8 {
    START;
    CENTER;
    END;
    SPACE_BETWEEN;
}

// What a widget is, kept on its node for tests, for tools and for a later accessibility export.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     button("OK");
// });
// frame(*ui);
// assert(find_role(*ui, .BUTTON).label == "OK");
// ```
Node_Role :: enum u8 {
    GROUP;
    TEXT;
    BUTTON;
    CHECKBOX;
    TEXT_FIELD;
    TEXT_EDITOR;
    SCROLL;
    SPLIT;
    TAB_LIST;
    TAB;
    LIST_ITEM;
    TREE_ITEM;
    SEPARATOR;
    POPUP; // a popup, menu or tooltip container in the overlay layer
    MENU;
    MENU_ITEM;
    MENU_BAR;
    COMBO_BOX;
    SLIDER;
    TOOLTIP;
    ICON;
    CUSTOM;
}

// Layout and paint options for a container or widget. Zero values mean "automatic" or "none", so a
// style is written with only what differs: `.{gap = 8, padding = 12}`.
//
// ```jai
// style := Node_Style.{ gap = 8, padding = 12, background = rgb(30, 30, 40), radius = 6 };
// assert(style.grow == 0); // zero means automatic
// ```
Node_Style :: struct {
    gap: float; // space between children
    padding: float; // space inside the edge, all sides
    padding_x: float; // added to `padding` on the left and right
    padding_y: float; // added to `padding` on the top and bottom
    grow: float; // share of the space left over in the parent's axis
    width: float; // fixed width (0: from content)
    height: float; // fixed height (0: from content)
    min_width: float; // no narrower, from content or when a row has too little room for what grows
    min_height: float; // no lower, in the same way
    align: Layout_Align; // placement of children across the axis
    justify: Layout_Justify; // placement of children along the axis
    background: Color; // alpha 0: none
    border_color: Color;
    border: float; // border width
    radius: float; // corner radius
    clip: bool; // clip children to the rectangle
    gradient: Color; // alpha 0: none. The fill runs from `background` to this colour
    gradient_angle: float; // radians; 0 runs from the top edge to the bottom edge
    shadow: Shadow; // a soft shadow behind the rectangle
    highlight: Color; // alpha 0: none. A one point line along the inside of the top edge
    outline: Color; // alpha 0: none. A ring drawn outside the rectangle, for focus
    outline_width: float;
    outline_offset: float; // the gap between the rectangle and the ring
    opacity: float; // 0 is opaque (1); the node and everything below it are drawn this strong
    highlight_width: float; // points; 0 is one. How thick the `highlight` line is
}

// A soft shadow behind a node. See `draw_shadow`.
//
// ```jai
// style := Node_Style.{ radius = 8, shadow = .{ color = rgb(0, 0, 0, 100), blur = 16, offset_y = 6 } };
// assert(style.shadow.blur == 16);
// ```
Shadow :: struct {
    color: Color; // alpha 0: none
    blur: float;
    offset_x: float;
    offset_y: float;
    spread: float;
}

#scope_module

// Whether two rectangles have the same position and size.
same_rect :: (a: UI_Rect, b: UI_Rect) -> bool {
    // jailint: allow(float_equality): rectangles are the same only when they match exactly
    return a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h;
}

// `value` rounded to the nearest whole number (halves go up).
//
// - value: the number to round.
round_half_up :: (value: float) -> float {
    return floor(value + 0.5);
}
