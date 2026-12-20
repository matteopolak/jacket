// A built-in icon set drawn as vectors: no image files and no fonts. Each icon is designed on a
// 16 by 16 grid and drawn from lines, rounded rectangles, circles and polygons, so it is
// anti-aliased, takes any colour and is crisp at 16 points on screens of any scale (strokes are a
// whole number of device pixels wide and straight lines sit on pixel centres).

// The icons. `NONE` draws nothing, so an option left at zero has no icon.
//
// ```jai
// icon_kind := Icon.PLAY;
// assert(icon_kind != .NONE);
// ```
Icon :: enum u8 {
    NONE;
    PLAY;
    PAUSE;
    STEP;
    STOP;
    MOVE;
    ROTATE;
    SCALE;
    RECT_TOOL;
    SELECT; // the pointer arrow
    HAND; // pan
    EYE;
    EYE_OFF;
    LOCK;
    PLUS;
    MINUS;
    CLOSE;
    GEAR;
    SEARCH;
    FOLDER;
    FILE;
    CUBE;
    SPHERE;
    LIGHT;
    CAMERA;
    GLOBE; // world space
    LOCAL; // local axes
    MAGNET; // snapping
    GRID;
    UNDO;
    REDO;
    SAVE;
    CHEVRON_RIGHT;
    CHEVRON_DOWN;
    CHEVRON_UP;
    CHEVRON_LEFT;
    CHECK;
    WARNING;
    ERROR;
    INFO;
    TRASH;
    COPY;
    LINK;
    NAV; // a flag, for navigation
    PARTICLES; // sparkles
    AUDIO; // a speaker
    // Entity and component kinds.
    EMPTY; // an empty or transform: axes
    MESH;
    CYLINDER;
    CAPSULE;
    PLANE;
    CONE;
    TORUS;
    SUN; // a directional light
    SPOT_LIGHT;
    RIGID_BODY;
    COLLIDER;
    CHARACTER; // a character controller
    AUDIO_LISTENER; // headphones
    NAV_AGENT;
    NAV_OBSTACLE;
    NAV_SURFACE;
    OFFMESH_LINK;
    ANIMATOR;
    SCRIPT; // braces
    PREFAB;
    TEXT_UI; // a T
    SPRITE;
    SKINNED_MESH; // a bone
    DECAL;
    REFLECTION_PROBE;
    TERRAIN;
    // Code symbols, for completions and outlines.
    SYMBOL_VARIABLE; // square brackets around a dot
    SYMBOL_FIELD; // a cell in a row
    SYMBOL_STRUCT; // a box holding a box
    SYMBOL_INTERFACE; // a ring on a stem
    SYMBOL_CONSTANT; // an equals sign
    SYMBOL_ENUM; // a list of bullets
    SYMBOL_ENUM_MEMBER; // one bullet in a frame
    SYMBOL_KEYWORD; // a key
    SYMBOL_SNIPPET; // a dashed frame
    SYMBOL_EVENT; // a bolt
    SYMBOL_OPERATOR; // a plus and a minus
    // File types.
    FOLDER_OPEN;
    SCENE; // a clapperboard
    IMAGE; // a texture
    MATERIAL; // a shaded sphere
    SHADER;
    WAVEFORM; // an audio clip
    KEYFRAME;
    ANIMATION_CLIP;
    FONT;
    FILE_BLANK; // an unknown file
    JAI_FILE; // the hand-drawn J of the Jai logo
    // Actions.
    MORE; // a vertical kebab
    MORE_HORIZONTAL;
    FILTER;
    SORT;
    REFRESH;
    PIN;
    EXPAND_ALL;
    COLLAPSE_ALL;
    ADD_COMPONENT;
    GRIP; // a drag handle
    STAR;
    HOME;
    ARROW_UP;
    ARROW_DOWN;
    ARROW_LEFT;
    ARROW_RIGHT;
    EXTERNAL_LINK;
    PLAY_IN_PLACE;
    RECORD;
    DEBUG; // a bug
    KEYBOARD;
    TERMINAL; // a prompt in a window
}

// The colour the editors give an icon of a kind of file or thing: folders gold, scripts violet, images orange. Other icons
// get the theme's muted text colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(icon_tint(.FOLDER) == icon_tint(.FOLDER_OPEN));
// assert(icon_tint(.FILE) == theme().text_muted);
// pop_ui();
// ```
icon_tint :: (kind: Icon) -> Color {
    if kind == {
        case .FOLDER; #through;
        case .FOLDER_OPEN; return to_linear(hex(0xE9C46AFF));
        case .SCENE; return to_linear(hex(0x9AB8FFFF));
        case .PREFAB; return to_linear(hex(0x5B9BFFFF));
        case .MESH; #through;
        case .MATERIAL; return to_linear(hex(0x8FD3FFFF));
        case .IMAGE; return to_linear(hex(0xFF9F6BFF));
        case .SHADER; return to_linear(hex(0x6BE3D2FF));
        case .WAVEFORM; return to_linear(hex(0xF29CD0FF));
        case .ANIMATION_CLIP; return to_linear(hex(0xFFC857FF));
        case .SCRIPT; return to_linear(hex(0xC9A0FFFF));
        case .JAI_FILE; return to_linear(hex(0xD9A441FF));
        case; return theme().text_muted;
    }
}

// The colour of the icon for a file or folder by its name: `icon_tint` of its icon, with the data and markup formats
// told apart (JSON, Markdown, configuration and web files each have their own), and a few languages their own.
//
// - name: the file's name or path; only the extension counts.
// - directory: the name is a folder.
//
// ```jai
// ui := headless();
// defer free(*ui);
// push_ui(*ui);
// assert(file_tint("a.json") != file_tint("a.md"));
// assert(file_tint("src", true) == icon_tint(.FOLDER));
// assert(file_tint("a.bin") == icon_tint(.FILE_BLANK));
// pop_ui();
// ```
file_tint :: (name: string, directory := false) -> Color {
    if directory return icon_tint(.FOLDER);

    lowered: [8] u8;
    kind, found := lowered_extension(name, *lowered);

    if found {
        if kind == "rs" return to_linear(hex(0xE8926BFF));
        if kind == "py" return to_linear(hex(0x6FB1E8FF));
        if kind == "js" || kind == "ts" || kind == "tsx" || kind == "jsx" return to_linear(hex(0xE8D26BFF));
        if kind == "json" return to_linear(hex(0xE8C26BFF));
        if kind == "md" return to_linear(hex(0x6FB1E8FF));
        if kind == "toml" || kind == "yaml" || kind == "yml" || kind == "ini" || kind == "cfg" return to_linear(hex(0xE8926BFF));
        if kind == "html" || kind == "css" || kind == "xml" return to_linear(hex(0x6BCFE3FF));
    }

    return icon_tint(file_icon(name));
}

// The icon for a file or folder by its name: Jai source is the Jai logo, other source code braces, images a texture, audio a waveform, fonts a glyph,
// shaders a shader, other text and data a page, anything else a blank page.
//
// - name: the file's name or path; only the extension counts.
// - directory: the name is a folder.
// - open: with `directory`, show it open.
//
// ```jai
// assert(file_icon("main.jai") == .JAI_FILE);
// assert(file_icon("main.rs") == .SCRIPT);
// assert(file_icon("logo.PNG") == .IMAGE);
// assert(file_icon("notes.txt") == .FILE);
// assert(file_icon("a.bin") == .FILE_BLANK);
// assert(file_icon("src", true) == .FOLDER);
// assert(file_icon("src", true, true) == .FOLDER_OPEN);
// ```
file_icon :: (name: string, directory := false, open := false) -> Icon {
    if directory return ifx open then Icon.FOLDER_OPEN else .FOLDER;

    lowered: [8] u8;
    kind, found := lowered_extension(name, *lowered);

    if !found return .FILE_BLANK;

    if kind == "jai" return .JAI_FILE;

    for SCRIPT_EXTENSIONS if kind == it return .SCRIPT;
    for IMAGE_EXTENSIONS if kind == it return .IMAGE;
    for AUDIO_EXTENSIONS if kind == it return .WAVEFORM;
    for FONT_EXTENSIONS if kind == it return .FONT;
    for SHADER_EXTENSIONS if kind == it return .SHADER;
    for TEXT_EXTENSIONS if kind == it return .FILE;

    return .FILE_BLANK;
}

// The extension of `name` in lower case, written into `buffer`. False for a name with no extension or one longer than
// the buffer.
lowered_extension :: (name: string, buffer: *[8] u8) -> string, bool {
    dot := -1;

    for < name {
        if it == #char "." || it == #char "/" || it == #char "\\" {
            dot = it_index;
            break;
        }
    }

    if dot < 0 || name[dot] != #char "." return "", false;

    extension := string.{ name.count - dot - 1, name.data + dot + 1 };

    if extension.count > buffer.count return "", false;

    for extension {
        buffer.*[it_index] = ifx it >= #char "A" && it <= #char "Z" then it + 32 else it;
    }

    return .{ extension.count, buffer.data }, true;
}

SCRIPT_EXTENSIONS :: string.["jai", "rs", "c", "h", "cc", "cpp", "hpp", "cs", "go", "py", "js", "ts", "tsx", "jsx", "java", "kt", "swift", "rb", "lua", "sh", "zig", "ps1"];
IMAGE_EXTENSIONS :: string.["png", "jpg", "jpeg", "gif", "bmp", "tga", "webp", "ico", "svg", "hdr"];
AUDIO_EXTENSIONS :: string.["wav", "mp3", "ogg", "flac", "aac", "m4a"];
FONT_EXTENSIONS :: string.["ttf", "otf", "woff", "woff2"];
SHADER_EXTENSIONS :: string.["wgsl", "glsl", "hlsl", "vert", "frag", "comp", "metal"];
TEXT_EXTENSIONS :: string.["txt", "md", "json", "toml", "yaml", "yml", "xml", "html", "css", "csv", "ini", "cfg", "lock", "log"];

// Options for the `icon` widget.
//
// ```jai
// options := Icon_Options.{ size = 24, muted = true };
// assert(options.color.a == 0);
// ```
Icon_Options :: struct {
    size: float; // points, square; 0 is the theme's `control_size`
    color: Color; // alpha 0 is the theme's text colour
    muted: bool; // use the theme's muted text colour
    accent: bool; // use the theme's accent colour
}

// A small icon.
//
// - kind: which icon.
// - options: size and colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     icon(.PLAY);
// });
// frame(*ui);
// node := find_role(*ui, .ICON);
// assert(node.natural.x == 16 && node.cmds.count > 0);
// ```
icon :: (kind: Icon, options: Icon_Options = .{}) -> *Node {
    node := widget(.LEAF, .ICON, .{});
    data := scoped_new(Icon_Data);
    data.kind = kind;
    data.options = options;

    node.paint_data = data;
    node.paint = (ui: *UI_State, node: *Node) {
        data := cast(*Icon_Data) node.paint_data;
        t := theme();
        color := t.text;

        if data.options.color.a > 0 color = data.options.color;
        else if data.options.accent color = t.accent;
        else if data.options.muted color = t.text_muted;

        draw_icon(ui, data.kind, node.rect, color);
    };

    node.measure = (ui: *UI_State, node: *Node) -> Vec2 {
        data := cast(*Icon_Data) node.paint_data;
        size := data.options.size;
        if size <= 0 size = theme().control_size;
        return .{ size, size };
    };

    set_label(node, tprint("%", kind));

    return node;
}

// Draw an icon into the middle of `rect`, as large as fits.
//
// - ui: the UI whose display list gets the entries.
// - kind: which icon.
// - rect: the area for it, in points; the icon is the largest square that fits.
// - color: the colour.
//
// ```jai
// ui := headless();
// defer free(*ui);
// draw_icon(*ui, .CHECK, .{ 10, 10, 16, 16 }, rgb(255, 255, 255));
// assert(ui.draw.cmds.count > 0);
// ```
draw_icon :: (ui: *UI_State, kind: Icon, rect: UI_Rect, color: Color) {
    if kind == .NONE || rect.w <= 0 || rect.h <= 0 return;

    scale := ui.text.scale;
    size := min(rect.w, rect.h);

    pen: Icon_Pen;
    pen.ui = ui;
    pen.k = size / 16;
    pen.x = round_half_up((rect.x + (rect.w - size) / 2) * scale) / scale;
    pen.y = round_half_up((rect.y + (rect.h - size) / 2) * scale) / scale;
    pen.scale = scale;
    pen.stroke = max(1.0, round_half_up(1.5 * pen.k * scale)) / scale;
    pen.color = color;

    paint_icon(*pen, kind);
}

#scope_module

Icon_Data :: struct {
    kind: Icon;
    options: Icon_Options;
}

// Draws in design units: 16 of them span the icon.
Icon_Pen :: struct {
    ui: *UI_State;
    x: float; // the icon's top left, in points
    y: float;
    k: float; // points per design unit
    scale: float; // device pixels per point
    stroke: float; // line width in points: a whole number of device pixels
    color: Color;
    mirror: bool; // draw left to right reversed (redo is undo mirrored)
}

pen_point :: (p: *Icon_Pen, gx: float, gy: float) -> Vec2 {
    x := ifx p.mirror then 16 - gx else gx;
    return .{ p.x + x * p.k, p.y + gy * p.k };
}

// The device coordinate that puts a line of `width` points on pixel centres or edges.
pen_snap :: (p: *Icon_Pen, v: float, width: float) -> float {
    device := v * p.scale;
    pixels := round_half_up(width * p.scale);
    odd := (cast(int) pixels) % 2 == 1;

    if odd return (floor(device) + 0.5) / p.scale;

    return round_half_up(device) / p.scale;
}

pen_line :: (p: *Icon_Pen, x0: float, y0: float, x1: float, y1: float, thickness: float = 1) {
    a := pen_point(p, x0, y0);
    b := pen_point(p, x1, y1);
    width := p.stroke * thickness;

    // jailint: allow(float_equality): only a line made exactly vertical or horizontal is snapped
    vertical, horizontal := a.x == b.x, a.y == b.y;

    if vertical {
        a.x = pen_snap(p, a.x, width);
        b.x = a.x;
    } else if horizontal {
        a.y = pen_snap(p, a.y, width);
        b.y = a.y;
    }

    draw_line(p.ui, a, b, width, p.color);
}

pen_path :: (p: *Icon_Pen, points: [] Vec2, closed: bool = false) {
    for 1..points.count - 1 pen_line(p, points[it - 1].x, points[it - 1].y, points[it].x, points[it].y);
    if closed pen_line(p, points[points.count - 1].x, points[points.count - 1].y, points[0].x, points[0].y);
}

pen_fill :: (p: *Icon_Pen, x: float, y: float, w: float, h: float, radius: float = 0) {
    x0 := ifx p.mirror then 16 - x - w else x;
    draw_rect(p.ui, .{ p.x + x0 * p.k, p.y + y * p.k, w * p.k, h * p.k }, p.color, radius * p.k);
}

// Outlines a box, snapped so its centre lands where `pen_line` puts a line through that centre.
pen_frame :: (p: *Icon_Pen, x: float, y: float, w: float, h: float, radius: float = 0) {
    x0 := ifx p.mirror then 16 - x - w else x;
    left, width := pen_span(p, p.x + (x0 + w / 2) * p.k, w * p.k);
    top, height := pen_span(p, p.y + (y + h / 2) * p.k, h * p.k);
    draw_rect(p.ui, .{ left, top, width, height }, .{}, radius * p.k, p.stroke, p.color);
}

// A span of about `length` around `centre` with whole-pixel ends, whose middle is snapped like a line.
pen_span :: (p: *Icon_Pen, centre: float, length: float) -> start: float, length: float {
    middle := pen_snap(p, centre, p.stroke);
    exact := length * p.scale;
    pixels := round_half_up(exact);

    // A line of odd width sits on a pixel centre, so the span needs an odd count of pixels; even, even.
    stroke_pixels := cast(int) round_half_up(p.stroke * p.scale);

    if (cast(int) pixels) % 2 != stroke_pixels % 2 pixels += ifx exact < pixels then -1.0 else 1.0;

    return middle - pixels / 2 / p.scale, pixels / p.scale;
}

pen_poly :: (p: *Icon_Pen, points: [] Vec2) {
    mapped: [8] Vec2;
    count := min(points.count, 8);

    for 0..count - 1 mapped[it] = pen_point(p, points[it].x, points[it].y);

    view: [] Vec2;
    view.count = count;
    view.data = mapped.data;
    draw_polygon(p.ui, view, p.color);
}

// Fills a shape made of convex pieces: `sizes` holds the corner count of each piece and `corners` all their corners in
// order, in design units.
pen_pieces :: (p: *Icon_Pen, sizes: [] u8, corners: [] Vec2) {
    mapped: [32] Vec2;
    first := 0;

    for size: sizes {
        count := cast(int) size;

        assert(count <= mapped.count);

        for 0..count - 1 mapped[it] = pen_point(p, corners[first + it].x, corners[first + it].y);

        view: [] Vec2;
        view.count = count;
        view.data = mapped.data;
        draw_polygon(p.ui, view, p.color);
        first += count;
    }
}

pen_tri :: (p: *Icon_Pen, ax: float, ay: float, bx: float, by: float, cx: float, cy: float) {
    draw_triangle(p.ui, pen_point(p, ax, ay), pen_point(p, bx, by), pen_point(p, cx, cy), p.color);
}

pen_disc :: (p: *Icon_Pen, cx: float, cy: float, r: float) {
    draw_circle(p.ui, pen_point(p, cx, cy), r * p.k, p.color);
}

pen_ring :: (p: *Icon_Pen, cx: float, cy: float, r: float) {
    draw_circle_outline(p.ui, pen_point(p, cx, cy), r * p.k + p.stroke / 2, p.stroke, p.color);
}

pen_arc :: (p: *Icon_Pen, cx: float, cy: float, r: float, start: float, sweep: float) {
    from := start;
    if p.mirror from = PI - start - sweep;
    draw_arc(p.ui, pen_point(p, cx, cy), r * p.k, from, sweep, p.stroke, p.color);
}

// An arrow head with its tip at (x, y) pointing along (dx, dy), `size` long.
pen_head :: (p: *Icon_Pen, x: float, y: float, dx: float, dy: float, size: float) {
    length := sqrt(dx * dx + dy * dy);
    ux := dx / length;
    uy := dy / length;
    bx := x - ux * size;
    by := y - uy * size;
    wx := -uy * size * 0.6;
    wy := ux * size * 0.6;

    pen_tri(p, x, y, bx + wx, by + wy, bx - wx, by - wy);
}

// A four pointed star: two thin diamonds.
pen_star :: (p: *Icon_Pen, cx: float, cy: float, r: float) {
    a: [4] Vec2 = .[.{ cx, cy - r }, .{ cx + r * 0.28, cy }, .{ cx, cy + r }, .{ cx - r * 0.28, cy }];
    b: [4] Vec2 = .[.{ cx - r, cy }, .{ cx, cy - r * 0.28 }, .{ cx + r, cy }, .{ cx, cy + r * 0.28 }];

    pen_poly(p, a);
    pen_poly(p, b);
}

// A polyline along part of an ellipse, from angle `from` to `to` (radians, clockwise on screen).
pen_ellipse_arc :: (p: *Icon_Pen, cx: float, cy: float, rx: float, ry: float, from: float, to: float) {
    points: [13] Vec2;

    for 0..12 {
        angle := from + (to - from) * it / 12.0;
        points[it] = .{ cx + rx * cos(angle), cy + ry * sin(angle) };
    }

    view: [] Vec2;
    view.count = 13;
    view.data = points.data;
    pen_path(p, view);
}

// Draws icon `kind` with the pen.
paint_icon :: (p: *Icon_Pen, kind: Icon) {
    if #complete kind == {
        case .NONE; // draws nothing
        case .PLAY;
            pen_tri(p, 4, 2, 13, 8, 4, 14);
        case .PAUSE;
            pen_fill(p, 3, 2, 4, 12, 1);
            pen_fill(p, 9, 2, 4, 12, 1);
        case .STEP;
            pen_tri(p, 2, 2.5, 10, 8, 2, 13.5);
            pen_fill(p, 11, 2.5, 3, 11, 1);
        case .STOP;
            pen_fill(p, 3, 3, 10, 10, 1.5);
        case .MOVE;
            pen_line(p, 8, 2, 8, 14);
            pen_line(p, 2, 8, 14, 8);
            pen_head(p, 8, 0.5, 0, -1, 3.5);
            pen_head(p, 8, 15.5, 0, 1, 3.5);
            pen_head(p, 0.5, 8, -1, 0, 3.5);
            pen_head(p, 15.5, 8, 1, 0, 3.5);
        case .ROTATE;
            pen_arc(p, 8, 8, 5, -PI * 0.5, PI * 1.45);
            ex := 8 + 5 * cos(PI * 0.95);
            ey := 8 + 5 * sin(PI * 0.95);

            pen_head(p, ex + 0.3, ey - 2.2, 0.3, -1, 4.2);
        case .SCALE;
            pen_frame(p, 2, 7, 7, 7, 1);
            pen_line(p, 7, 9, 13, 3);
            pen_head(p, 14.5, 1.5, 1, -1, 5);
        case .RECT_TOOL;
            pen_frame(p, 3, 4, 10, 8);
            pen_fill(p, 1.5, 2.5, 3, 3, 0.5);
            pen_fill(p, 11.5, 2.5, 3, 3, 0.5);
            pen_fill(p, 1.5, 10.5, 3, 3, 0.5);
            pen_fill(p, 11.5, 10.5, 3, 3, 0.5);
        case .SELECT;
            pen_tri(p, 3, 1.5, 3, 13, 6.5, 10);
            pen_tri(p, 3, 1.5, 6.5, 10, 12, 9);
            pen_line(p, 7.8, 10.5, 10.8, 14.5, 1.3);
        case .HAND;
            pen_fill(p, 3.5, 7, 9, 7, 2.5);
            pen_fill(p, 4, 3, 2, 7, 1);
            pen_fill(p, 6.5, 1.5, 2, 8, 1);
            pen_fill(p, 9, 2.5, 2, 7, 1);
            pen_fill(p, 11.5, 5, 2, 6, 1);
        case .EYE;
            draw_ellipse(p.ui, pen_point(p, 8, 8), 7 * p.k, 4.3 * p.k, p.color, p.stroke);
            pen_disc(p, 8, 8, 2);
        case .EYE_OFF;
            draw_ellipse(p.ui, pen_point(p, 8, 8), 7 * p.k, 4.3 * p.k, p.color, p.stroke);
            pen_line(p, 2.5, 13.5, 13.5, 2.5, 1.2);
        case .LOCK;
            pen_fill(p, 3, 7, 10, 7.5, 1.5);
            pen_arc(p, 8, 6.5, 3.2, PI, PI);
            pen_line(p, 4.8, 6.5, 4.8, 8);
            pen_line(p, 11.2, 6.5, 11.2, 8);
        case .PLUS;
            pen_line(p, 8, 3, 8, 13);
            pen_line(p, 3, 8, 13, 8);
        case .MINUS;
            pen_line(p, 3, 8, 13, 8);
        case .CLOSE;
            pen_line(p, 4, 4, 12, 12);
            pen_line(p, 12, 4, 4, 12);
        case .GEAR;
            pen_ring(p, 8, 8, 3.6);

            for 0..7 {
                angle := it * PI / 4;
                pen_line(p, 8 + 5.4 * cos(angle), 8 + 5.4 * sin(angle), 8 + 6.8 * cos(angle), 8 + 6.8 * sin(angle), 1.5);
            }
        case .SEARCH;
            pen_ring(p, 6.5, 6.5, 4.5);
            pen_line(p, 10, 10, 14, 14, 1.3);
        case .FOLDER;
            pen_fill(p, 1.5, 3, 5.5, 4, 1);
            pen_fill(p, 1.5, 5, 13, 8.5, 1.5);
        case .FILE;
            pen_frame(p, 3.5, 1.5, 9, 13, 1);
            pen_line(p, 6, 6, 10, 6, 0.8);
            pen_line(p, 6, 8.5, 10, 8.5, 0.8);
            pen_line(p, 6, 11, 9, 11, 0.8);
        case .CUBE;
            outline: [6] Vec2 = .[.{ 8, 1.5 }, .{ 14, 4.75 }, .{ 14, 11.25 }, .{ 8, 14.5 }, .{ 2, 11.25 }, .{ 2, 4.75 }];

            pen_path(p, outline, true);
            pen_line(p, 8, 8, 2, 4.75, 0.8);
            pen_line(p, 8, 8, 14, 4.75, 0.8);
            pen_line(p, 8, 8, 8, 14.5, 0.8);
        case .SPHERE;
            pen_ring(p, 8, 8, 6);
            draw_ellipse(p.ui, pen_point(p, 8, 8), 6 * p.k, 2.2 * p.k, p.color, p.stroke * 0.7);
        case .LIGHT;
            pen_ring(p, 8, 6, 3.8);
            pen_fill(p, 6, 11, 4, 1.6, 0.8);
            pen_fill(p, 6.5, 13.2, 3, 1.4, 0.7);
            pen_line(p, 8, 0.5, 8, 1.4, 1.2);
            pen_line(p, 1.8, 2.3, 2.7, 3.2, 1.2);
            pen_line(p, 14.2, 2.3, 13.3, 3.2, 1.2);
        case .CAMERA;
            pen_frame(p, 1.5, 4.5, 9.5, 8, 1.5);
            pen_poly(p, .[.{ 11.5, 8.5 }, .{ 14.5, 6 }, .{ 14.5, 11 }]);
        case .GLOBE;
            pen_ring(p, 8, 8, 6.3);
            draw_ellipse(p.ui, pen_point(p, 8, 8), 2.8 * p.k, 6.3 * p.k, p.color, p.stroke * 0.7);
            pen_line(p, 1.7, 8, 14.3, 8, 0.7);
        case .LOCAL;
            pen_line(p, 3, 13, 3, 2.5);
            pen_line(p, 3, 13, 13.5, 13);
            pen_line(p, 3, 13, 10.5, 6, 0.8);
            pen_head(p, 3, 1, 0, -1, 3);
            pen_head(p, 15, 13, 1, 0, 3);
            pen_head(p, 11.5, 5, 1, -1, 3);
        case .MAGNET;
            pen_arc(p, 8, 7.5, 4.2, 0, PI);
            pen_line(p, 3.8, 7.5, 3.8, 3, 1.7);
            pen_line(p, 12.2, 7.5, 12.2, 3, 1.7);
            pen_fill(p, 2.5, 1.5, 2.6, 2.2);
            pen_fill(p, 10.9, 1.5, 2.6, 2.2);
        case .GRID;
            pen_frame(p, 2, 2, 12, 12);
            pen_line(p, 6, 2, 6, 14, 0.7);
            pen_line(p, 10, 2, 10, 14, 0.7);
            pen_line(p, 2, 6, 14, 6, 0.7);
            pen_line(p, 2, 10, 14, 10, 0.7);
        case .UNDO;
            pen_arc(p, 8, 9, 4.5, -PI * 0.5, PI * 1.05);
            pen_head(p, 4.5, 4.5, -1, 0, 4);
        case .REDO;
            p.mirror = true;
            pen_arc(p, 8, 9, 4.5, -PI * 0.5, PI * 1.05);
            pen_head(p, 4.5, 4.5, -1, 0, 4);
            p.mirror = false;
        case .SAVE;
            pen_frame(p, 2, 2, 12, 12, 1.5);
            pen_fill(p, 5, 2, 6, 4.5);
            pen_frame(p, 4.5, 9, 7, 5, 0.5);
        case .CHEVRON_RIGHT;
            pen_path(p, .[.{ 6, 3 }, .{ 11, 8 }, .{ 6, 13 }]);
        case .CHEVRON_DOWN;
            pen_path(p, .[.{ 3, 6 }, .{ 8, 11 }, .{ 13, 6 }]);
        case .CHEVRON_UP;
            pen_path(p, .[.{ 3, 10 }, .{ 8, 5 }, .{ 13, 10 }]);
        case .CHEVRON_LEFT;
            pen_path(p, .[.{ 10, 3 }, .{ 5, 8 }, .{ 10, 13 }]);
        case .CHECK;
            pen_path(p, .[.{ 3, 8.5 }, .{ 6.5, 12 }, .{ 13, 4.5 }]);
        case .WARNING;
            pen_path(p, .[.{ 8, 2 }, .{ 14.5, 13.5 }, .{ 1.5, 13.5 }], true);
            pen_line(p, 8, 6.2, 8, 9.6);
            pen_disc(p, 8, 11.7, 0.9);
        case .ERROR;
            pen_ring(p, 8, 8, 6.3);
            pen_line(p, 5.5, 5.5, 10.5, 10.5);
            pen_line(p, 10.5, 5.5, 5.5, 10.5);
        case .INFO;
            pen_ring(p, 8, 8, 6.3);
            pen_disc(p, 8, 4.9, 0.9);
            pen_line(p, 8, 7.3, 8, 11.5);
        case .TRASH;
            pen_line(p, 2.5, 4, 13.5, 4);
            pen_path(p, .[.{ 6, 4 }, .{ 6, 2 }, .{ 10, 2 }, .{ 10, 4 }]);
            pen_path(p, .[.{ 4, 4.5 }, .{ 4.8, 14 }, .{ 11.2, 14 }, .{ 12, 4.5 }]);
            pen_line(p, 7, 7, 7, 12, 0.7);
            pen_line(p, 9, 7, 9, 12, 0.7);
        case .COPY;
            pen_frame(p, 2, 5, 8, 9, 1);
            pen_path(p, .[.{ 6, 4.5 }, .{ 6, 2 }, .{ 14, 2 }, .{ 14, 11 }, .{ 11, 11 }]);
        case .LINK;
            pen_frame(p, 1.5, 5.5, 7.5, 5, 2.5);
            pen_frame(p, 7, 5.5, 7.5, 5, 2.5);
        case .NAV;
            pen_line(p, 4, 1.5, 4, 14.5);
            pen_poly(p, .[.{ 4, 2.5 }, .{ 13.5, 5.5 }, .{ 4, 9 }]);
        case .PARTICLES;
            pen_star(p, 6.5, 9.5, 5.5);
            pen_star(p, 12.5, 4, 2.8);
            pen_star(p, 12.5, 12.5, 2);
        case .AUDIO;
            pen_fill(p, 1.5, 6, 3.5, 4, 0.5);
            pen_poly(p, .[.{ 5, 6 }, .{ 9, 3 }, .{ 9, 13 }, .{ 5, 10 }]);
            pen_arc(p, 9, 8, 3.2, -PI * 0.3, PI * 0.6);
            pen_arc(p, 9, 8, 5.6, -PI * 0.3, PI * 0.6);
        case .EMPTY;
            pen_line(p, 8, 8, 8, 2.5);
            pen_line(p, 8, 8, 13.5, 8);
            pen_line(p, 8, 8, 3.5, 12.5);
            pen_head(p, 8, 1, 0, -1, 3);
            pen_head(p, 15, 8, 1, 0, 3);
            pen_head(p, 2.3, 13.7, -1, 1, 3);
            pen_disc(p, 8, 8, 1.5);
        case .MESH;
            outline: [6] Vec2 = .[.{ 8, 1.5 }, .{ 14, 4.75 }, .{ 14, 11.25 }, .{ 8, 14.5 }, .{ 2, 11.25 }, .{ 2, 4.75 }];

            pen_path(p, outline, true);
            pen_poly(p, .[.{ 8, 2.5 }, .{ 13, 5.2 }, .{ 8, 8 }, .{ 3, 5.2 }]);
            pen_line(p, 8, 8, 8, 14.5, 0.8);
        case .CYLINDER;
            draw_ellipse(p.ui, pen_point(p, 8, 4), 5.5 * p.k, 2.3 * p.k, p.color, p.stroke);
            pen_line(p, 2.5, 4, 2.5, 12);
            pen_line(p, 13.5, 4, 13.5, 12);
            pen_ellipse_arc(p, 8, 12, 5.5, 2.3, 0, PI);
        case .CAPSULE;
            pen_frame(p, 4.5, 1.5, 7, 13, 3.5);
            pen_line(p, 4.5, 6, 11.5, 6, 0.7);
            pen_line(p, 4.5, 10, 11.5, 10, 0.7);
        case .PLANE;
            pen_path(p, .[.{ 2, 11.5 }, .{ 5, 4.5 }, .{ 14, 4.5 }, .{ 11, 11.5 }], true);
            pen_line(p, 3.5, 8, 12.5, 8, 0.6);
        case .CONE;
            pen_line(p, 8, 1.8, 2.5, 12);
            pen_line(p, 8, 1.8, 13.5, 12);
            pen_ellipse_arc(p, 8, 12, 5.5, 2.3, 0, PI);
        case .TORUS;
            draw_ellipse(p.ui, pen_point(p, 8, 8), 6.5 * p.k, 4.5 * p.k, p.color, p.stroke);
            draw_ellipse(p.ui, pen_point(p, 8, 8), 2.6 * p.k, 1.4 * p.k, p.color, p.stroke * 0.7);
        case .SUN;
            pen_disc(p, 8, 8, 3);

            for 0..7 {
                angle := it * PI / 4;
                pen_line(p, 8 + 5.4 * cos(angle), 8 + 5.4 * sin(angle), 8 + 7 * cos(angle), 8 + 7 * sin(angle), 1.2);
            }
        case .SPOT_LIGHT;
            pen_disc(p, 8, 3.2, 2);
            pen_path(p, .[.{ 6.3, 6 }, .{ 2.5, 14 }, .{ 13.5, 14 }, .{ 9.7, 6 }]);
            pen_line(p, 6.5, 11, 9.5, 11, 0.7);
        case .RIGID_BODY;
            pen_disc(p, 8, 5, 3.5);
            pen_line(p, 1.5, 14, 14.5, 14);
            pen_line(p, 8, 9.5, 8, 11.5, 0.9);
            pen_head(p, 8, 12.8, 0, 1, 2.2);
        case .COLLIDER;
            pen_path(p, .[.{ 2.5, 6 }, .{ 2.5, 2.5 }, .{ 6, 2.5 }]);
            pen_path(p, .[.{ 10, 2.5 }, .{ 13.5, 2.5 }, .{ 13.5, 6 }]);
            pen_path(p, .[.{ 13.5, 10 }, .{ 13.5, 13.5 }, .{ 10, 13.5 }]);
            pen_path(p, .[.{ 6, 13.5 }, .{ 2.5, 13.5 }, .{ 2.5, 10 }]);
            pen_disc(p, 8, 8, 1.5);
        case .CHARACTER;
            pen_disc(p, 8, 4, 2.4);
            pen_poly(p, .[.{ 3, 14.5 }, .{ 3.8, 9.5 }, .{ 6.2, 7.8 }, .{ 9.8, 7.8 }, .{ 12.2, 9.5 }, .{ 13, 14.5 }]);
        case .AUDIO_LISTENER;
            pen_arc(p, 8, 8.5, 5.5, PI, PI);
            pen_fill(p, 2, 8, 3, 5.5, 1.2);
            pen_fill(p, 11, 8, 3, 5.5, 1.2);
        case .NAV_AGENT;
            pen_disc(p, 5.5, 3.8, 2);
            pen_poly(p, .[.{ 2.5, 14 }, .{ 3.2, 8.5 }, .{ 7.8, 8.5 }, .{ 8.5, 14 }]);
            pen_line(p, 10.5, 8, 13.5, 8);
            pen_head(p, 15.3, 8, 1, 0, 4);
        case .NAV_OBSTACLE;
            pen_ring(p, 8, 8, 6.3);
            pen_fill(p, 4.5, 7, 7, 2, 0.6);
        case .NAV_SURFACE;
            pen_path(p, .[.{ 4.5, 4 }, .{ 11.5, 4 }, .{ 15, 13 }, .{ 1, 13 }], true);
            pen_line(p, 8, 4, 8, 13, 0.7);
            pen_line(p, 2.9, 8.5, 13.1, 8.5, 0.7);
        case .OFFMESH_LINK;
            pen_disc(p, 3, 12, 1.8);
            pen_disc(p, 13, 12, 1.8);
            for 0..3 pen_arc(p, 8, 12, 5, PI + it * 0.78 + 0.1, 0.5);
        case .ANIMATOR;
            pen_path(p, .[.{ 3.5, 11 }, .{ 8, 4.5 }, .{ 12.5, 9.5 }], false);
            pen_poly(p, .[.{ 3.5, 8.8 }, .{ 5.7, 11 }, .{ 3.5, 13.2 }, .{ 1.3, 11 }]);
            pen_poly(p, .[.{ 8, 2.3 }, .{ 10.2, 4.5 }, .{ 8, 6.7 }, .{ 5.8, 4.5 }]);
            pen_poly(p, .[.{ 12.5, 7.3 }, .{ 14.7, 9.5 }, .{ 12.5, 11.7 }, .{ 10.3, 9.5 }]);
        case .JAI_FILE;
            pen_pieces(p, JAI_ICON_SIZES, JAI_ICON_CORNERS);
        case .SCRIPT;
            pen_path(p, .[.{ 6.2, 2.5 }, .{ 4.7, 3.2 }, .{ 4.7, 6.8 }, .{ 2.8, 8 }, .{ 4.7, 9.2 }, .{ 4.7, 12.8 }, .{ 6.2, 13.5 }]);
            pen_path(p, .[.{ 9.8, 2.5 }, .{ 11.3, 3.2 }, .{ 11.3, 6.8 }, .{ 13.2, 8 }, .{ 11.3, 9.2 }, .{ 11.3, 12.8 }, .{ 9.8, 13.5 }]);
        case .PREFAB;
            outline: [6] Vec2 = .[.{ 8, 1.5 }, .{ 14, 4.75 }, .{ 14, 11.25 }, .{ 8, 14.5 }, .{ 2, 11.25 }, .{ 2, 4.75 }];

            pen_path(p, outline, true);
            pen_poly(p, .[.{ 2.6, 5.4 }, .{ 7.5, 8.1 }, .{ 7.5, 13.5 }, .{ 2.6, 10.8 }]);
            pen_line(p, 8, 8, 14, 4.75, 0.8);
        case .TEXT_UI;
            pen_line(p, 3, 3.5, 13, 3.5, 1.2);
            pen_line(p, 8, 3.5, 8, 13, 1.2);
        case .IMAGE; #through;
        case .SPRITE;
            pen_frame(p, 1.5, 2.5, 13, 11, 1.5);
            pen_path(p, .[.{ 3, 11.5 }, .{ 6.2, 7.5 }, .{ 8.7, 10.2 }, .{ 10.2, 8.7 }, .{ 13, 11.5 }]);
            pen_disc(p, 11, 5.6, 1.3);
        case .SKINNED_MESH;
            pen_line(p, 4, 12, 12, 4, 1.2);
            pen_disc(p, 3, 11, 1.7);
            pen_disc(p, 5, 13, 1.7);
            pen_disc(p, 11, 3, 1.7);
            pen_disc(p, 13, 5, 1.7);
        case .DECAL;
            pen_path(p, .[.{ 2.5, 4 }, .{ 13.5, 4 }, .{ 13.5, 13 }, .{ 2.5, 13 }], true);
            pen_star(p, 8, 8.5, 3.6);
        case .REFLECTION_PROBE;
            pen_ring(p, 8, 8, 6.3);
            pen_arc(p, 8, 8, 3.2, PI * 1.1, PI * 0.55);
            pen_disc(p, 8, 8, 1.2);
        case .TERRAIN;
            pen_tri(p, 1, 13.5, 6, 4, 11, 13.5);
            pen_tri(p, 7.5, 13.5, 11.5, 6.5, 15, 13.5);
        case .SYMBOL_VARIABLE;
            pen_path(p, .[.{ 6, 3.5 }, .{ 3, 3.5 }, .{ 3, 12.5 }, .{ 6, 12.5 }]);
            pen_path(p, .[.{ 10, 3.5 }, .{ 13, 3.5 }, .{ 13, 12.5 }, .{ 10, 12.5 }]);
            pen_disc(p, 8, 8, 1.4);
        case .SYMBOL_FIELD;
            pen_frame(p, 1.5, 4.5, 13, 7, 1.2);
            pen_line(p, 6, 4.5, 6, 11.5, 0.9);
        case .SYMBOL_STRUCT;
            pen_frame(p, 2, 2, 12, 12, 1.5);
            pen_fill(p, 5, 5, 6, 6, 1);
        case .SYMBOL_INTERFACE;
            pen_ring(p, 10, 8, 3.2);
            pen_line(p, 2, 8, 6.8, 8);
        case .SYMBOL_CONSTANT;
            pen_line(p, 3.5, 6, 12.5, 6);
            pen_line(p, 3.5, 10, 12.5, 10);
        case .SYMBOL_ENUM;
            for row: 0..2 {
                pen_fill(p, 2, 2.9 + row * 4.4, 3, 2.4, 0.6);
                pen_line(p, 7, 4.1 + row * 4.4, 14, 4.1 + row * 4.4, 0.9);
            }
        case .SYMBOL_ENUM_MEMBER;
            pen_frame(p, 1.5, 4.5, 13, 7, 1.2);
            pen_disc(p, 5, 8, 1.3);
            pen_line(p, 8, 8, 11.5, 8, 0.9);
        case .SYMBOL_KEYWORD;
            pen_ring(p, 4.8, 8, 2.6);
            pen_line(p, 7.4, 8, 14, 8);
            pen_line(p, 11, 8, 11, 11, 0.9);
            pen_line(p, 13.5, 8, 13.5, 11, 0.9);
        case .SYMBOL_SNIPPET;
            pen_path(p, .[.{ 2.5, 6 }, .{ 2.5, 2.5 }, .{ 6, 2.5 }]);
            pen_path(p, .[.{ 10, 2.5 }, .{ 13.5, 2.5 }, .{ 13.5, 6 }]);
            pen_path(p, .[.{ 13.5, 10 }, .{ 13.5, 13.5 }, .{ 10, 13.5 }]);
            pen_path(p, .[.{ 6, 13.5 }, .{ 2.5, 13.5 }, .{ 2.5, 10 }]);
        case .SYMBOL_EVENT;
            pen_tri(p, 9.5, 1.5, 4, 9, 8.5, 9);
            pen_tri(p, 7.5, 7, 12, 7, 6.5, 14.5);
        case .SYMBOL_OPERATOR;
            pen_line(p, 2.5, 5, 7.5, 5);
            pen_line(p, 5, 2.5, 5, 7.5);
            pen_line(p, 8.5, 11, 13.5, 11);
            pen_line(p, 13, 3, 3, 13, 0.8);
        case .FOLDER_OPEN;
            pen_fill(p, 1.5, 2.5, 5.5, 4, 1);
            pen_poly(p, .[.{ 3.6, 6.5 }, .{ 15, 6.5 }, .{ 12.6, 13.5 }, .{ 1.2, 13.5 }]);
        case .SCENE;
            pen_frame(p, 2, 6, 12, 7.5, 1);
            pen_frame(p, 2, 2.5, 12, 3.5, 0.5);
            pen_line(p, 5.5, 2.5, 4, 6, 0.9);
            pen_line(p, 9, 2.5, 7.5, 6, 0.9);
            pen_line(p, 12.5, 2.5, 11, 6, 0.9);
        case .MATERIAL;
            pen_ring(p, 8, 8, 6.3);
            draw_arc(p.ui, pen_point(p, 8, 8), 2.5 * p.k, PI * 0.5, PI, 5 * p.k, p.color);
        case .SHADER;
            pen_path(p, .[.{ 5.5, 4 }, .{ 1.5, 8 }, .{ 5.5, 12 }]);
            pen_path(p, .[.{ 10.5, 4 }, .{ 14.5, 8 }, .{ 10.5, 12 }]);
            pen_line(p, 9, 3, 7, 13, 0.9);
        case .WAVEFORM;
            pen_line(p, 2.5, 6, 2.5, 10);
            pen_line(p, 5.2, 3.5, 5.2, 12.5);
            pen_line(p, 8, 1.8, 8, 14.2);
            pen_line(p, 10.8, 4.5, 10.8, 11.5);
            pen_line(p, 13.5, 6.5, 13.5, 9.5);
        case .KEYFRAME;
            pen_poly(p, .[.{ 8, 2 }, .{ 14, 8 }, .{ 8, 14 }, .{ 2, 8 }]);
        case .ANIMATION_CLIP;
            pen_path(p, .[.{ 8, 1.8 }, .{ 13, 6.8 }, .{ 8, 11.8 }, .{ 3, 6.8 }], true);
            pen_line(p, 2, 14.5, 14, 14.5);
        case .FONT;
            pen_path(p, .[.{ 1.5, 13 }, .{ 5, 3 }, .{ 8.5, 13 }]);
            pen_line(p, 2.9, 9.5, 7.1, 9.5, 0.8);
            pen_ring(p, 11.6, 10.6, 2.2);
            pen_line(p, 13.8, 8.4, 13.8, 13, 0.9);
        case .FILE_BLANK;
            pen_frame(p, 3.5, 1.5, 9, 13, 1);
        case .MORE;
            pen_disc(p, 8, 3.2, 1.3);
            pen_disc(p, 8, 8, 1.3);
            pen_disc(p, 8, 12.8, 1.3);
        case .MORE_HORIZONTAL;
            pen_disc(p, 3.2, 8, 1.3);
            pen_disc(p, 8, 8, 1.3);
            pen_disc(p, 12.8, 8, 1.3);
        case .FILTER;
            pen_poly(p, .[.{ 1.5, 3 }, .{ 14.5, 3 }, .{ 9.5, 8.5 }, .{ 6.5, 8.5 }]);
            pen_poly(p, .[.{ 6.5, 8.5 }, .{ 9.5, 8.5 }, .{ 9.5, 13.5 }, .{ 6.5, 12 }]);
        case .SORT;
            pen_line(p, 2, 4, 14, 4);
            pen_line(p, 2, 8, 10, 8);
            pen_line(p, 2, 12, 6, 12);
        case .REFRESH;
            pen_arc(p, 8, 9, 4.5, -PI * 0.2, PI * 1.5);
            angle := PI * 1.3;
            tx := -sin(angle);
            ty := cos(angle);

            pen_head(p, 8 + 4.5 * cos(angle) + tx * 1.8, 9 + 4.5 * sin(angle) + ty * 1.8, tx, ty, 4);
        case .PIN;
            pen_poly(p, .[.{ 5.5, 1.8 }, .{ 10.5, 1.8 }, .{ 10, 7 }, .{ 6, 7 }]);
            pen_poly(p, .[.{ 3.5, 9.2 }, .{ 12.5, 9.2 }, .{ 10, 7 }, .{ 6, 7 }]);
            pen_line(p, 8, 9, 8, 14.5);
        case .EXPAND_ALL;
            pen_path(p, .[.{ 4, 6 }, .{ 8, 2.5 }, .{ 12, 6 }]);
            pen_path(p, .[.{ 4, 10 }, .{ 8, 13.5 }, .{ 12, 10 }]);
        case .COLLAPSE_ALL;
            pen_path(p, .[.{ 4, 2.5 }, .{ 8, 6 }, .{ 12, 2.5 }]);
            pen_path(p, .[.{ 4, 13.5 }, .{ 8, 10 }, .{ 12, 13.5 }]);
        case .ADD_COMPONENT;
            pen_frame(p, 1.5, 1.5, 13, 13, 2.5);
            pen_line(p, 8, 5, 8, 11);
            pen_line(p, 5, 8, 11, 8);
        case .GRIP;
            for row: 0..2 {
                pen_disc(p, 6, 3.5 + row * 4.5, 1.1);
                pen_disc(p, 10, 3.5 + row * 4.5, 1.1);
            }
        case .STAR;
            inner: [5] Vec2;

            for 0..4 {
                angle := -PI * 0.5 + PI * 0.2 + it * PI * 0.4;
                inner[it] = .{ 8 + 3.1 * cos(angle), 8.5 + 3.1 * sin(angle) };
            }

            pen_poly(p, inner);

            for 0..4 {
                tip := -PI * 0.5 + it * PI * 0.4;
                left := tip - PI * 0.2;
                right := tip + PI * 0.2;
                pen_tri(p, 8 + 7 * cos(tip), 8.5 + 7 * sin(tip), 8 + 3.1 * cos(left), 8.5 + 3.1 * sin(left), 8 + 3.1 * cos(right), 8.5 + 3.1 * sin(right));
            }
        case .HOME;
            pen_path(p, .[.{ 1.8, 8 }, .{ 8, 2.3 }, .{ 14.2, 8 }]);
            pen_path(p, .[.{ 3.8, 7 }, .{ 3.8, 13.7 }, .{ 12.2, 13.7 }, .{ 12.2, 7 }]);
            pen_line(p, 6.8, 13.7, 6.8, 10.2, 0.9);
            pen_line(p, 9.2, 13.7, 9.2, 10.2, 0.9);
        case .ARROW_UP;
            pen_line(p, 8, 14, 8, 4);
            pen_head(p, 8, 1.8, 0, -1, 4.5);
        case .ARROW_DOWN;
            pen_line(p, 8, 2, 8, 12);
            pen_head(p, 8, 14.2, 0, 1, 4.5);
        case .ARROW_LEFT;
            pen_line(p, 14, 8, 4, 8);
            pen_head(p, 1.8, 8, -1, 0, 4.5);
        case .ARROW_RIGHT;
            pen_line(p, 2, 8, 12, 8);
            pen_head(p, 14.2, 8, 1, 0, 4.5);
        case .EXTERNAL_LINK;
            pen_path(p, .[.{ 7, 3.5 }, .{ 3, 3.5 }, .{ 3, 13 }, .{ 12.5, 13 }, .{ 12.5, 9 }]);
            pen_line(p, 8, 8, 13, 3);
            pen_head(p, 14.7, 1.3, 1, -1, 5);
        case .PLAY_IN_PLACE;
            pen_frame(p, 1.5, 2.5, 13, 11, 1.5);
            pen_tri(p, 6, 5.2, 11, 8, 6, 10.8);
        case .RECORD;
            pen_disc(p, 8, 8, 5);
        case .DEBUG;
            draw_ellipse(p.ui, pen_point(p, 8, 9.5), 3.4 * p.k, 4.4 * p.k, p.color);
            pen_disc(p, 8, 4.3, 2);
            pen_line(p, 4.6, 8, 1.8, 6.5, 0.9);
            pen_line(p, 4.4, 10.5, 1.5, 10.5, 0.9);
            pen_line(p, 4.8, 13, 2.2, 14.5, 0.9);
            pen_line(p, 11.4, 8, 14.2, 6.5, 0.9);
            pen_line(p, 11.6, 10.5, 14.5, 10.5, 0.9);
            pen_line(p, 11.2, 13, 13.8, 14.5, 0.9);
        case .KEYBOARD;
            pen_frame(p, 1, 2.5, 14, 11, 2);
            for col: 0..2 pen_fill(p, 3.75 + col * 3.25, 5.25, 2, 2, 0.4);

            pen_line(p, 5, 10, 11, 10);
        case .TERMINAL;
            pen_frame(p, 1, 2.5, 14, 11, 2);
            pen_path(p, .[.{ 4.5, 5.5 }, .{ 7, 8 }, .{ 4.5, 10.5 }]);
            pen_line(p, 8.5, 10.5, 11.5, 10.5);
    }
}
