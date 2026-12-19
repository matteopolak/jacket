// Text with real fonts: families found by name among the project's font files and the installed ones,
// and the layout that turns a `Text` into glyph quads. Each line is shaped (`Font_Module.shaped_sdf_run`) and its
// glyphs are signed distance fields, measured in ems, so one glyph serves every size and the layout needs
// no GPU.

// The game's fonts: one text system, the faces loaded so far and the families it can find.
//
// - synthetic: use fixed synthetic metrics instead of the platform's fonts (tests set it): every
//   character is 0.6 of the size wide and nothing is drawn.
Game_Fonts :: struct {
    text: Font_Module.Text_System;
    synthetic: bool;
    root: string; // where the project's font files are looked for: the asset root
    faces: [..] Resolved_Face;
    project: Font_Module.Font_Catalog;
    installed: Font_Module.Font_Catalog;
    project_scanned: bool;
    installed_scanned: bool;
    started: bool;
    packaged: [..] Packaged_Face;
}

// A face built into the game (modules/Script_Build/fonts.jai): what a `Text` asks for and the font file's bytes.
Packaged_Face :: struct {
    family: string;
    weight: s32;
    italic: bool;
    face_index: int;
    name: string; // the font file's name
    data: string; // the font file, part of the program
}

// A family, weight and slant already looked up, and the font it named.
Resolved_Face :: struct {
    family: string; // interned
    weight: s32;
    italic: bool;
    font: Font_Module.Font_Id;
    file: string; // "" for the default font
}

// Release the fonts and the catalogs.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// font_for(*fonts, "", 400, false);
// free(*fonts);
// ```
free :: (fonts: *Game_Fonts) {
    Font_Module.free(*fonts.text);
    Font_Module.free(*fonts.project);
    Font_Module.free(*fonts.installed);

    for fonts.faces free(it.file.data);

    for fonts.packaged {
        free(it.family.data);
        free(it.name.data);
    }

    array_free(fonts.faces);
    array_free(fonts.packaged);
    fonts.* = .{};
}

// The font for a family, weight and slant. The faces built into the game come first (`add_packaged_font`,
// the only fonts a browser has), then the project's font files (under `root`), then the installed fonts; a family found in neither gives the default font. "" is the default font's own
// family. Each answer is kept, so asking again costs a lookup.
//
// - fonts: the game's fonts.
// - family: a family name, such as "DejaVu Sans"; case does not matter.
// - weight: 100 to 900; 400 is regular, 700 bold. The nearest weight the family has is used.
// - italic: whether to prefer an italic face.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// defer free(*fonts);
// assert(font_for(*fonts, "No Such Family", 400, false) == .SANS);
// ```
font_for :: (fonts: *Game_Fonts, family: string, weight: s32, italic: bool) -> Font_Module.Font_Id {
    start_fonts(fonts);

    for fonts.faces {
        if it.weight == weight && it.italic == italic && same_family(it.family, family) return it.font;
    }

    resolved := Resolved_Face.{ family = intern(family), weight = weight, italic = italic, font = .SANS };

    packaged_font, packaged_name, packaged := load_packaged_face(fonts, family, weight, italic);

    if packaged {
        resolved.font = packaged_font;
        resolved.file = copy_string(packaged_name);
    } else if !fonts.synthetic {
        wanted := family;

        // The default font's own family gives its bold and italic faces.
        if !wanted.count && (weight != 400 || italic) wanted = default_family(fonts);

        if wanted.count {
            face, found := find_face(fonts, wanted, weight, italic);

            if found {
                font, loaded := Font_Module.load_font(*fonts.text, face.file, face.face_index);

                if loaded {
                    resolved.font = font;
                    resolved.file = copy_string(face.file);
                }
            }
        }
    }

    array_add(*fonts.faces, resolved);

    return resolved.font;
}

// The families the game can use: the project's first, then the installed ones, each list sorted by
// name. The strings belong to the fonts.
//
// - fonts: the game's fonts.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// defer free(*fonts);
// project, installed := font_families(*fonts);
// assert(project.count == 0 && installed.count == 0); // synthetic fonts look for no files
// ```
font_families :: (fonts: *Game_Fonts) -> project: [] Font_Module.Font_Family, installed: [] Font_Module.Font_Family {
    if fonts.synthetic return .[], .[];

    scan_project_fonts(fonts);
    scan_installed_fonts(fonts);

    return fonts.project.families, fonts.installed.families;
}

// Builds a font face into the game, for a `Text` that asks for this family, weight and slant: the game uses it
// before any font file it finds. A game's build calls it from `register_scripts` for the faces its scenes use
// (modules/Script_Build/fonts.jai), so they work on any machine and in the browser.
//
// - fonts: the game's fonts.
// - family, weight, italic: as a `Text` names them; "" is the default font.
// - face_index: which face of a `.ttc` collection.
// - name: the font file's name.
// - data: the font file's bytes. They are not copied, so they must outlive the fonts (part of the program).
//
// ```jai,no_run
// add_packaged_font(*game.fonts, "Inter", 700, false, 0, "Inter-Bold.otf", #run read_entire_file("Inter-Bold.otf"));
// ```
add_packaged_font :: (fonts: *Game_Fonts, family: string, weight: s32, italic: bool, face_index: int, name: string, data: string) {
    array_add(*fonts.packaged, .{ copy_string(family), weight, italic, face_index, copy_string(name), data });
}

// The file a family's face comes from and what it says about itself, its license (`embedding`) included,
// for showing a font before it is used. False when the family is not found or there are no font files.
//
// - fonts: the game's fonts.
// - family, weight, italic: as `font_for` takes them.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// defer free(*fonts);
// face, found := font_face_for(*fonts, "No Such Family", 400, false);
// assert(!found);
// ```
font_face_for :: (fonts: *Game_Fonts, family: string, weight: s32, italic: bool) -> Font_Module.Font_Face, bool {
    if fonts.synthetic return .{}, false;

    wanted := family;
    if !wanted.count wanted = default_family(fonts);
    if !wanted.count return .{}, false;

    return find_face(fonts, wanted, weight, italic);
}

// --- Layout ---------------------------------------------------------------------------------------

// One quad of laid-out text, in the text's units (pixels, or world units for text in the world) from
// its anchor, y down. Draw `rect` with the SDF atlas between `uv` (u0, v0, u1, v1), covered where the
// field is above `edge`.
Text_Quad :: struct {
    x: float;
    y: float;
    w: float;
    h: float;
    uv: Vec4;
    color: Color;
    edge: float; // the atlas value at the shape's edge, 0 to 1
}

// Laid-out text: its quads, shadows first, then outlines, then the letters, and the block they fill.
Text_Layout :: struct {
    quads: [..] Text_Quad;
    width: float; // the block, from the anchor's side
    height: float;
    lines: int;
    size: float; // the size used: smaller than asked when `.SHRINK` shrank it
    overflowed: bool; // some text did not fit the box (it was cut, ended with "…" or shrunk)
}

// How far text with no box may grow from its anchor before it wraps, on each side; 0 does not wrap.
// Text anchored on its left (`.LEFT`, or `.START` in left-to-right text) grows into `right`; text anchored
// on its right (`.RIGHT`, or `.START` in right-to-left text) into `left`. Centered text does not wrap.
Text_Wrap :: struct {
    right: float;
    left: float;
}

// Lay out `text` into `layout`, which is cleared first. The arrays use `context.allocator`.
//
// - fonts: the game's fonts.
// - text: the text and its style.
// - wrap: the room to wrap in when the box has none, by the side the text grows into.
// - layout: where the quads go.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// defer free(*fonts);
// layout: Text_Layout;
// defer array_free(layout.quads);
// layout_text(*fonts, .{ text = "hello world", size = 10, box = .{ 40, 0 } }, .{}, *layout);
// assert(layout.lines == 2); // "hello" is 30 wide, so "world" wraps
// ```
layout_text :: (fonts: *Game_Fonts, text: Text, wrap: Text_Wrap, layout: *Text_Layout) {
    start_fonts(fonts);
    array_reset_keeping_memory(*layout.quads);

    items: [..] Text_Item;
    items.allocator = temp;
    base := font_for(fonts, text.font, text.weight, text.italic);

    plain := gather_items(fonts, text, base, *items);

    // The first paragraph's direction says which side of the block the anchor is on.
    block_rtl := first_rtl(items);
    width := ifx text.box.x > 0 then text.box.x else wrap_room(wrap, text.align, block_rtl);
    size := text.size;
    lines: [..] Text_Line;
    lines.allocator = temp;

    // Shrinking steps the size down until the text fits; the steps are counted, so it always ends.
    for step: 0..SHRINK_STEPS {
        break_lines(items, size, text.letter_spacing, width, *lines);

        if text.overflow != .SHRINK || fits(lines, text, size, width) break;
        if step == SHRINK_STEPS break;

        size *= SHRINK_FACTOR;
        layout.overflowed = true;
    }

    ascent, descent := vertical_metrics(fonts, base);
    line_step := text.line_height * size;
    allowed := lines.count;

    if text.box.y > 0 && (text.overflow == .CLIP || text.overflow == .ELLIPSIS) {
        allowed = max(1, cast(int) floor(text.box.y / line_step + 0.001));
        if allowed < lines.count layout.overflowed = true;
        allowed = min(allowed, lines.count);
    }

    if text.overflow == .ELLIPSIS && allowed < lines.count {
        end_with_ellipsis(fonts, items, base, text, size, width, *lines[allowed - 1]);
    }

    widest := 0.0;
    for 0..allowed - 1 widest = max(widest, lines[it].width);

    block_width := ifx text.box.x > 0 then text.box.x else widest;
    content_height := allowed * line_step;
    block_height := ifx text.box.y > 0 then text.box.y else content_height;

    // The block's anchor follows the first line's direction, each line its own paragraph's.
    left := -block_width * align_fraction(text.align, block_rtl);
    top := -block_height * side_fraction(cast(int) text.vertical);
    first_top := top + (block_height - content_height) * side_fraction(cast(int) text.vertical);

    // The space a line leaves above and below its letters is shared equally.
    first_baseline := first_top + (line_step - (ascent + descent) * size) / 2 + ascent * size;

    clip := text.overflow == .CLIP && (text.box.x > 0 || text.box.y > 0);
    clip_right := ifx text.box.x > 0 then left + text.box.x else FLOAT_MAX;
    clip_bottom := ifx text.box.y > 0 then top + text.box.y else FLOAT_MAX;

    shadows: [..] Text_Quad;
    outlines: [..] Text_Quad;
    letters: [..] Text_Quad;

    shadows.allocator = temp;
    outlines.allocator = temp;
    letters.allocator = temp;

    opacity := clamp(text.opacity, 0, 1);
    shadow := text.shadow_color;
    shadow.a *= opacity;
    outline := text.outline_color;
    outline.a *= opacity;
    has_shadow := shadow.a > 0 && (text.shadow_offset.x != 0 || text.shadow_offset.y != 0);
    has_outline := outline.a > 0 && text.outline_width > 0;

    spacing := text.letter_spacing * size;

    // One glyph's quad, with its shadow and outline, from its pen position `x` on the line at `baseline`.
    add_glyph :: (x: float, baseline: float, glyph: Font_Module.Sdf_Glyph, color: Color) #expand {
        quad := Text_Quad.{
            x = x + glyph.left * `size,
            y = baseline - glyph.top * `size,
            w = glyph.width * `size,
            h = glyph.height * `size,
            uv = .{ glyph.u0, glyph.v0, glyph.u1, glyph.v1 },
            color = color,
            edge = FILL_EDGE,
        };

        quad.color.a *= `opacity;

        outline_edge := FILL_EDGE;
        if `has_outline outline_edge = edge_at(-`text.outline_width, glyph.spread);

        if `clip && !crop(*quad, `left, `top, `clip_right, `clip_bottom) return;

        if `has_shadow {
            dropped := quad;
            dropped.x += `text.shadow_offset.x * `size;
            dropped.y += `text.shadow_offset.y * `size;
            dropped.color = `shadow;
            dropped.edge = outline_edge;
            array_add(*`shadows, dropped);
        }

        if `has_outline {
            ring := quad;
            ring.color = `outline;
            ring.edge = outline_edge;
            array_add(*`outlines, ring);
        }

        array_add(*`letters, quad);
    }

    for line_index: 0..allowed - 1 {
        line := lines[line_index];
        rtl := line_rtl(items, line);
        pen := left + (block_width - line.width) * align_fraction(text.align, rtl);
        baseline := first_baseline + line_index * line_step;

        // The ellipsis ends the line on its end side: the left in right-to-left text.
        if rtl && line.has_extra {
            if line.extra.glyph.visible add_glyph(pen, baseline, line.extra.glyph, line.extra.color);
            pen += line.extra.advance * size + spacing;
        }

        // The line is shaped without the spaces it ends with, which show nothing.
        end := line.first + line.count;

        while end > line.first && items[end - 1].space end -= 1;

        if end > line.first {
            run := shape_items(fonts, plain, items, line.first, end, ifx rtl then .RIGHT_TO_LEFT else .LEFT_TO_RIGHT);
            start := items[line.first].byte;

            for run.glyphs {
                // Letter spacing goes after every cluster, in the order they show.
                item := items[item_at(items, line.first, end, start + run.clusters[it.cluster].start)];
                add_glyph(pen + it.x * size + it.cluster * spacing, baseline - it.y * size, it.glyph, item.color);
            }

            pen += run.width * size + run.clusters.count * spacing;
        }

        if !rtl && line.has_extra && line.extra.glyph.visible add_glyph(pen, baseline, line.extra.glyph, line.extra.color);
    }

    // Shadows under outlines under letters.
    for shadows array_add(*layout.quads, it);
    for outlines array_add(*layout.quads, it);
    for letters array_add(*layout.quads, it);

    layout.width = block_width;
    layout.height = block_height;
    layout.lines = allowed;
    layout.size = size;

    if text.overflow != .SHRINK && !layout.overflowed && width > 0 {
        for 0..allowed - 1 if lines[it].width > width + 0.001 layout.overflowed = true;
    }
}

#scope_module

// The atlas value on a glyph's outline: 128 of 255 (`Font_Module.get_sdf_glyph`).
FILL_EDGE :: 128.0 / 255.0;

SHRINK_STEPS :: 40;
SHRINK_FACTOR :: 0.92;

ELLIPSIS :: 0x2026;

// One character of the text, the markup taken out: where it is in the plain text, its font, how far it
// moves the pen (in ems) and its color. A shaped cluster's width is its first character's advance, and
// the others in it have none, so kerning, ligatures and joined letters measure as they draw.
Text_Item :: struct {
    code: u32;
    byte: int; // where it starts in the plain text
    bytes: int;
    font: Font_Module.Font_Id;
    glyph: Font_Module.Sdf_Glyph; // only for the ellipsis, which is not shaped
    advance: float;
    color: Color;
    newline: bool;
    space: bool;
    spaced: bool; // it starts a cluster, so letter spacing follows it
    rtl: bool; // its paragraph reads right to left
}

// A run of items on one line, then `extra` (the ellipsis) when it has one.
Text_Line :: struct {
    first: int;
    count: int;
    width: float; // trailing spaces not counted
    has_extra: bool;
    extra: Text_Item;
}

// The packaged face for a family, weight and slant, loaded; false when the game has none for it.
load_packaged_face :: (fonts: *Game_Fonts, family: string, weight: s32, italic: bool) -> Font_Module.Font_Id, name: string, bool {
    for fonts.packaged {
        if it.weight != weight || it.italic != italic || !same_family(it.family, family) continue;

        for loaded: fonts.text.fonts {
            if loaded.face && loaded.face_index == it.face_index && loaded.name == it.name return Font_Module.font_id(it_index), it.name, true;
        }

        // The text system keeps its own copy of the bytes, which stay part of the program.
        font, ok := Font_Module.load_font_data(*fonts.text, copy_string(it.data), it.name, it.face_index);
        if !ok return .SANS, "", false;

        return font, it.name, true;
    }

    return .SANS, "", false;
}

start_fonts :: (fonts: *Game_Fonts) {
    if fonts.started return;

    fonts.started = true;

    if fonts.synthetic || Font_Module.load_system_fonts(*fonts.text) != "" {
        Font_Module.add_synthetic_font(*fonts.text);
        fonts.synthetic = true;
    }
}

same_family :: (a: string, b: string) -> bool {
    if a.count != b.count return false;

    for 0..a.count - 1 {
        x := a[it];
        y := b[it];

        if x >= #char "A" && x <= #char "Z" x += 32;
        if y >= #char "A" && y <= #char "Z" y += 32;
        if x != y return false;
    }

    return true;
}

scan_project_fonts :: (fonts: *Game_Fonts) {
    if fonts.project_scanned return;

    fonts.project_scanned = true;

    if fonts.root.count fonts.project = Font_Module.scan_font_folders(.[fonts.root]);
}

scan_installed_fonts :: (fonts: *Game_Fonts) {
    if fonts.installed_scanned return;

    fonts.installed_scanned = true;
    fonts.installed = Font_Module.scan_system_fonts();
}

find_face :: (fonts: *Game_Fonts, family: string, weight: s32, italic: bool) -> Font_Module.Font_Face, bool {
    scan_project_fonts(fonts);

    face, found := Font_Module.pick_face(fonts.project, family, weight, italic);
    if found return face, true;

    scan_installed_fonts(fonts);

    return Font_Module.pick_face(fonts.installed, family, weight, italic);
}

// The family of the font `.SANS` is, from its file; "" when it has none.
default_family :: (fonts: *Game_Fonts) -> string {
    if fonts.text.sans < 0 return "";

    font := fonts.text.fonts[fonts.text.sans];
    if !font.name.count return "";

    info, ok := Font_Module.font_info(font.name, font.face_index);
    if !ok return "";

    family := intern(info.family);

    Font_Module.free(*info);

    return family;
}

// Ascent and descent of a font, in ems.
vertical_metrics :: (fonts: *Game_Fonts, font: Font_Module.Font_Id) -> ascent: float, descent: float {
    metrics := Font_Module.font_metrics(*fonts.text, font, Font_Module.SDF_PIXELS);

    return metrics.ascent / Font_Module.SDF_PIXELS, metrics.descent / Font_Module.SDF_PIXELS;
}

// The characters of `text`, each with its font and color, measured; returns the text without its markup
// (in temporary storage), which the items point into.
gather_items :: (fonts: *Game_Fonts, text: Text, base: Font_Module.Font_Id, items: *[..] Text_Item) -> string {
    bold := 0;
    italic := 0;
    colors: [..] Color;
    colors.allocator = temp;
    plain: [..] u8;
    plain.allocator = temp;
    s := text.text;
    i := 0;

    while i < s.count {
        if text.rich && s[i] == #char "[" {
            if i + 1 < s.count && s[i + 1] == #char "[" {
                i += 1; // "[[" is a literal "["
            } else {
                close := i + 1;
                while close < s.count && s[close] != #char "]" close += 1;

                if close < s.count {
                    tag := string.{ close - i - 1, s.data + i + 1 };

                    if apply_tag(tag, *bold, *italic, *colors) {
                        i = close + 1;
                        continue;
                    }
                }
            }
        }

        code, length := Utf8.decode(s, i);

        if length == 0 {
            code = 0xFFFD; // a byte that starts no character
            length = 1;
        }

        i += length;

        font := base;

        if bold || italic {
            weight := ifx bold then max(text.weight, 700) else text.weight;
            font = font_for(fonts, text.font, weight, text.italic || italic > 0);
        }

        item: Text_Item;
        item.code = code;
        item.byte = plain.count;
        item.font = font;
        item.color = ifx colors.count then colors[colors.count - 1] else text.color;
        item.newline = code == #char "\n";
        item.space = code == #char " " || code == #char "\t";

        encoded: [4] u8;

        item.bytes = Utf8.encode(code, encoded.data);
        for 0..item.bytes - 1 array_add(*plain, encoded[it]);

        array_add(items, item);
    }

    text_plain := string.{ plain.count, plain.data };

    // Each paragraph is shaped once to measure it.
    first := 0;

    while first < items.count {
        end := first;
        while end < items.count && !items.*[end].newline end += 1;

        if end > first {
            run := shape_items(fonts, text_plain, items.*, first, end);
            start := items.*[first].byte;

            for run.clusters {
                item := *items.*[item_at(items.*, first, end, start + it.start)];
                item.advance += it.width;
                item.spaced = true;
            }

            for k: first..end - 1 items.*[k].rtl = run.rtl;
        }

        first = end + 1;
    }

    return text_plain;
}

// The shaped run of items `first` to `end` (not included), with each one's font, in a paragraph of
// `direction` (`.AUTO`: its first strong letter's).
shape_items :: (fonts: *Game_Fonts, plain: string, items: [..] Text_Item, first: int, end: int, direction := Font_Module.Unicode_Text.Text_Direction.AUTO) -> *Font_Module.Sdf_Run {
    spans: [..] Font_Module.Font_Span;
    spans.allocator = temp;

    start := items[first].byte;
    last := items[end - 1];

    for k: first..end - 1 {
        if !spans.count || spans[spans.count - 1].font != items[k].font array_add(*spans, .{ items[k].byte - start, items[k].font });
    }

    return Font_Module.shaped_sdf_run(*fonts.text, .{ last.byte + last.bytes - start, plain.data + start }, spans, direction);
}

// The item among `first` to `end` (not included) that the plain text's byte `byte` is part of.
item_at :: (items: [..] Text_Item, first: int, end: int, byte: int) -> int {
    low := first;
    high := end - 1;

    while low < high {
        middle := (low + high + 1) / 2;

        if items[middle].byte <= byte low = middle;
        else high = middle - 1;
    }

    return low;
}

// How far an item moves the pen with `spacing` ems of letter spacing, in ems.
step :: (item: Text_Item, spacing: float) -> float {
    return item.advance + ifx item.spaced then spacing else 0;
}

// Applies one markup tag; false when `tag` is not one, so it stays as text.
apply_tag :: (tag: string, bold: *int, italic: *int, colors: *[..] Color) -> bool {
    if tag == "b" {
        bold.* += 1;
        return true;
    }

    if tag == "/b" {
        bold.* = max(bold.* - 1, 0);
        return true;
    }

    if tag == "i" {
        italic.* += 1;
        return true;
    }

    if tag == "/i" {
        italic.* = max(italic.* - 1, 0);
        return true;
    }

    if tag == "/color" {
        if colors.count colors.count -= 1;
        return true;
    }

    PREFIX :: "color=#";

    if tag.count == PREFIX.count + 6 && string.{ PREFIX.count, tag.data } == PREFIX {
        value: u32;

        for 0..5 {
            c := tag[PREFIX.count + it];
            digit: u32;

            if c >= #char "0" && c <= #char "9" digit = c - #char "0";
            else if c >= #char "a" && c <= #char "f" digit = c - #char "a" + 10;
            else if c >= #char "A" && c <= #char "F" digit = c - #char "A" + 10;
            else return false;

            value = (value << 4) | digit;
        }

        encoded := Srgba8.{ cast(u8) ((value >> 16) & 0xFF), cast(u8) ((value >> 8) & 0xFF), cast(u8) (value & 0xFF), 255 };

        array_add(colors, to_linear(encoded));

        return true;
    }

    return false;
}

// Break `items` into lines at most `width` wide (0: only at newlines), between words, or between letters
// for a word longer than a line.
break_lines :: (items: [..] Text_Item, size: float, spacing: float, width: float, lines: *[..] Text_Line) {
    array_reset_keeping_memory(lines);

    line: Text_Line;
    pen := 0.0;
    i := 0;

    finish :: () #expand {
        `line.width = 0;
        `pen = 0;

        // Its width without the spaces it ends with.
        x := 0.0;

        for j: `line.first..`line.first + `line.count - 1 {
            x += step(`items[j], `spacing) * `size;
            if !`items[j].space `line.width = x - `spacing * `size;
        }

        array_add(`lines, `line);
    }

    while i < items.count {
        item := items[i];

        if item.newline {
            finish();
            line = .{ first = i + 1 };
            i += 1;
            continue;
        }

        if item.space {
            // A space that a wrap would put at the start of a line is dropped.
            if line.count == 0 && lines.count && !items[i - 1].newline {
                line.first = i + 1;
            } else {
                line.count += 1;
                pen += step(item, spacing) * size;
            }

            i += 1;
            continue;
        }

        // The word starting here, and how wide it is.
        end := i;
        word := 0.0;

        while end < items.count && !items[end].space && !items[end].newline {
            word += step(items[end], spacing) * size;
            end += 1;
        }

        if width > 0 && line.count > 0 && pen + word - spacing * size > width + 0.001 {
            finish();
            line = .{ first = i };

            // The spaces that ended the last line stay there.
        }

        for j: i..end - 1 {
            advance := step(items[j], spacing) * size;

            if width > 0 && line.count > 0 && pen + advance - spacing * size > width + 0.001 {
                finish();
                line = .{ first = j };
            }

            line.count += 1;
            pen += advance;
        }

        i = end;
    }

    finish();
}

// Whether lines fit `text`'s box at `size`.
fits :: (lines: [..] Text_Line, text: Text, size: float, width: float) -> bool {
    if width > 0 {
        for lines if it.width > width + 0.001 return false;
    }

    return text.box.y <= 0 || lines.count * text.line_height * size <= text.box.y + 0.001;
}

// Shorten `line` until it and an ellipsis fit `width`, then put the ellipsis after it.
end_with_ellipsis :: (fonts: *Game_Fonts, items: [..] Text_Item, font: Font_Module.Font_Id, text: Text, size: float, width: float, line: *Text_Line) {
    dots: Text_Item;
    dots.code = ELLIPSIS;
    dots.font = font;
    dots.color = text.color;
    dots.glyph = Font_Module.get_sdf_glyph(*fonts.text, ELLIPSIS, font);
    dots.advance = dots.glyph.advance;

    if line.count > 0 dots.color = items[line.first + line.count - 1].color;

    dots_width := dots.advance * size;

    // Drop letters, then the spaces before the dots.
    while line.count > 0 {
        last := items[line.first + line.count - 1];
        if !last.space && (width <= 0 || line_width(items, line.*, size, text.letter_spacing) + dots_width <= width + 0.001) break;
        line.count -= 1;
    }

    line.extra = dots;
    line.has_extra = true;
    line.width = line_width(items, line.*, size, text.letter_spacing) + dots_width;
}

line_width :: (items: [..] Text_Item, line: Text_Line, size: float, spacing: float) -> float {
    x := 0.0;

    for j: line.first..line.first + line.count - 1 x += step(items[j], spacing) * size;

    return x - ifx line.count then spacing * size else 0;
}

// 0 for the start side, 0.5 for the middle and 1 for the end side of an alignment.
side_fraction :: (value: int) -> float {
    return value * 0.5;
}

// How far across its room a line sits: 0 on the left, 0.5 in the middle, 1 on the right. `START` and
// `END` follow `rtl`, the line's direction.
align_fraction :: (align: Text_Align, rtl: bool) -> float {
    if align == {
        case .LEFT; return 0;
        case .CENTER; return 0.5;
        case .RIGHT; return 1;
        case .START; return ifx rtl then 1.0 else 0.0;
        case .END; return ifx rtl then 0.0 else 1.0;
    }

    return 0;
}

// Whether the text's first paragraph reads right to left.
first_rtl :: (items: [..] Text_Item) -> bool {
    for items if !it.newline return it.rtl;

    return false;
}

// The room text with no box has to grow into: on the side away from its anchor.
wrap_room :: (wrap: Text_Wrap, align: Text_Align, rtl: bool) -> float {
    if align == {
        case .LEFT; return wrap.right;
        case .RIGHT; return wrap.left;
        case .START; return ifx rtl then wrap.left else wrap.right;
        case .END; return ifx rtl then wrap.right else wrap.left;
        case .CENTER; return 0;
    }

    return 0;
}

// Whether a line reads right to left: its paragraph's direction. An empty line takes the one before it.
line_rtl :: (items: [..] Text_Item, line: Text_Line) -> bool {
    if line.first < items.count && !items[line.first].newline return items[line.first].rtl;
    if line.first > 0 && line.first - 1 < items.count return items[line.first - 1].rtl;

    return false;
}

// The atlas value at `distance` ems from the outline (negative is outside).
edge_at :: (distance: float, spread: float) -> float {
    if spread <= 0 return FILL_EDGE;

    t := (128 + distance / spread * 127) / 255;

    return clamp(t, 1.0 / 255, FILL_EDGE);
}

// Cut `quad` to the rectangle, moving its texture coordinates with it; false when nothing is left.
crop :: (quad: *Text_Quad, left: float, top: float, right: float, bottom: float) -> bool {
    x0 := max(quad.x, left);
    y0 := max(quad.y, top);
    x1 := min(quad.x + quad.w, right);
    y1 := min(quad.y + quad.h, bottom);

    if x1 <= x0 || y1 <= y0 return false;

    du := (quad.uv.z - quad.uv.x) / quad.w;
    dv := (quad.uv.w - quad.uv.y) / quad.h;

    quad.uv = .{ quad.uv.x + (x0 - quad.x) * du, quad.uv.y + (y0 - quad.y) * dv, quad.uv.x + (x1 - quad.x) * du, quad.uv.y + (y1 - quad.y) * dv };
    quad.x = x0;
    quad.y = y0;
    quad.w = x1 - x0;
    quad.h = y1 - y0;

    return true;
}

#scope_export
