// The font picker. A FONT field (a `string` member marked `@font`, as `Text.font`) shows its family in
// that family's own face and opens a searchable list of the families the game can use: the default,
// then the project's font files, then the installed fonts, each drawn in its own face. A font whose
// license does not let a game ship it is marked. Beside the family, a menu chooses among the faces the
// family has, which sets the struct's `weight` and `italic` next to the field.

// The list's items for the game's fonts, in order: "Default", the project's families, the installed
// ones. Families whose fonts may not be shipped carry the reason in `warning`. `current` is the item
// of `family`, or -1.
//
// ```jai
// fonts: Game_Fonts;
// fonts.synthetic = true;
// defer free(*fonts);
// request: Pick_Request;
// current := add_font_choices(*request, *fonts, "");
// assert(request.items.count == 1 && request.items[0].name == "Default" && current == 0);
// for request.items {
//     free(it.name.data);
//     free(it.category.data);
//     free(it.font_file.data);
//     free(it.warning.data);
// }
// array_free(request.items);
// ```
add_font_choices :: (request: *Pick_Request, fonts: *Game_Fonts, family: string) -> current: s64 {
    current := -1;

    pick_add(request, .{ id = 0, name = "Default", icon = .TEXT_UI, tint = TINT_MESH });
    if !family.count current = 0;

    project, installed := font_families(fonts);

    add :: (families: [] Font_Family, category: string) #expand {
        for families {
            if !it.faces.count continue;

            id := cast(s64) `request.items.count;
            face := regular_face(it);
            warning := "";

            allowed, why := may_package(face.embedding);

            if !allowed warning = why;

            pick_add(`request, .{ id = id, name = it.name, category = category, icon = .TEXT_UI, tint = TINT_MESH, font_file = face.file, face_index = cast(s32) face.face_index, warning = warning });

            if `current < 0 && equal_nocase(it.name, `family) `current = id;
        }
    }

    add(project, "Project fonts");
    add(installed, "Installed fonts");

    return current;
}

// The face a family is shown in: its regular upright one, else the nearest.
regular_face :: (family: Font_Family) -> Font_Face {
    best := family.faces[0];

    for family.faces {
        if it.italic != best.italic {
            if !it.italic best = it;
            continue;
        }

        if abs(it.weight - 400) < abs(best.weight - 400) best = it;
    }

    return best;
}

equal_nocase :: (a: string, b: string) -> bool {
    return a.count == b.count && contains_nocase(a, b);
}

// The font to draw a preview in: loaded into the UI's text system the first time, found there after.
preview_font :: (ui: *UI_State, file: string, face_index: s32) -> Font_Id {
    font, ok := load_font(*ui.text, file, face_index);

    return ifx ok then font else .SANS;
}

// --- The field ---

Font_Widget :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
    weight: Field; // the struct's `weight` and `italic`, beside the field
    italic: Field;
    has_face_fields: bool;
    faces: [..] Font_Face; // the family's faces, for the face menu (copied strings)
    face_names: [..] string;
    face_choice: *Signal(int);
    family: string; // the family the faces were read for
    popup: Popup;
    node: *Node;
}

Font_Pick :: struct {
    ed: *Editor;
    target: Edit_Target;
    field: Field;
}

font_pick :: (data: *void, item: *Pick_Item) {
    pick := cast(*Font_Pick) data;
    family := ifx item.id == 0 then "" else intern(item.name);

    edit_all(pick.ed, pick.target, pick.field, bytes_of(*family));
}

// Opens the list of font families for a FONT field.
open_font_picker :: (ed: *Editor, anchor: UI_Rect, target: Edit_Target, field: Field) -> Popup {
    request := New(Pick_Request);
    request.placeholder = "Search fonts";
    request.pick = font_pick;
    request.width = max(anchor.w, 280);

    pick := New(Font_Pick);
    pick.ed = ed;
    pick.target = target;
    pick.field = field;
    request.data = pick;

    request.current = add_font_choices(request, *ed.game.fonts, font_family_of(ed, target, field));

    return open_pick_list(ed, anchor, request);
}

// The family a FONT field holds now.
font_family_of :: (ed: *Editor, target: Edit_Target, field: Field) -> string {
    base := target_base(ed.game, target);
    if !base return "";

    return (cast(*string) (base + field.offset)).*;
}

font_widget_paint :: (ui: *UI_State, node: *Node) {
    w := cast(*Font_Widget) node.paint_data;

    get(w.ed.values_signal);
    t := theme();
    r := node.rect;
    interaction := interaction_of(node);

    draw_input_box(ui, r, interaction.hover_t, ifx is_open(w.popup) then 1.0 else 0.0);

    family := font_family_of(w.ed, w.target, w.field);
    mixed := field_is_mixed(w.ed, w.target, w.field);
    style := control_text(mixed || !family.count);

    if family.count && !mixed {
        face, found := font_face_for(*w.ed.game.fonts, family, 400, false);
        if found style.font = preview_font(ui, face.file, cast(s32) face.face_index);
    }

    text := ifx mixed then "—" else ifx family.count then family else "Default";

    draw_text_in(ui, .{ r.x, r.y, r.w - 24, r.h }, r.x + 8, text, style);
    draw_icon(ui, .SEARCH, inset(.{ r.x + r.w - 22, r.y + 3, 18, r.h - 6 }, 2), ifx interaction.hovered then t.text else t.text_muted);
}

font_widget_open :: (w: *Font_Widget) {
    if is_open(w.popup) {
        close_popup(w.popup);
        return;
    }

    w.popup = open_font_picker(w.ed, w.node.rect, w.target, w.field);
}

// The struct's `weight` and `italic` beside a FONT field, which the face menu sets.
face_fields :: (target: Edit_Target, field: Field) -> weight: Field, italic: Field, ok: bool {
    if target.raw || target.component < 0 return .{}, .{}, false;

    info := component_registry[target.component].info;
    if !info || info.type != .STRUCT return .{}, .{}, false;

    fields := struct_fields(cast(*Type_Info_Struct) info,, temp);
    prefix := slice(field.name, 0, field.name.count - field.label.count);
    weight := find_field(fields, tprint("%weight", prefix));
    italic := find_field(fields, tprint("%italic", prefix));

    if !weight || !italic || weight.kind != .INT || italic.kind != .BOOL return .{}, .{}, false;

    return weight.*, italic.*, true;
}

// Reads the faces of the field's family into the face menu, when the family changed.
refresh_faces :: (w: *Font_Widget) {
    get(w.ed.values_signal);

    family := font_family_of(w.ed, w.target, w.field);
    if family == w.family && w.faces.count return;

    w.family = family;
    free_faces(w);

    wanted := family;
    if !wanted.count {
        face, found := font_face_for(*w.ed.game.fonts, "", 400, false);
        if found wanted = intern(face.family);
    }

    project, installed := font_families(*w.ed.game.fonts);

    for list: [] Font_Family.[project, installed] {
        for list {
            if !equal_nocase(it.name, wanted) continue;

            for face: it.faces {
                array_add(*w.faces, .{ family = copy_string(face.family), style = copy_string(face.style), weight = face.weight, italic = face.italic });
                array_add(*w.face_names, copy_string(face.style));
            }

            break list;
        }
    }

    set(w.face_choice, nearest_face(w));
}

free_faces :: (w: *Font_Widget) {
    for *w.faces free(it);
    for w.face_names Basic.free(it.data);

    array_reset(*w.faces);
    array_reset(*w.face_names);
}

// The face nearest the struct's weight and slant.
nearest_face :: (w: *Font_Widget) -> int {
    base := target_base(w.ed.game, w.target);
    if !base || !w.has_face_fields || !w.faces.count return 0;

    weight := (cast(*s32) (base + w.weight.offset)).*;
    italic := (cast(*bool) (base + w.italic.offset)).*;
    best := 0;

    for w.faces {
        b := w.faces[best];
        if (it.italic == italic) != (b.italic == italic) {
            if it.italic == italic best = it_index;
            continue;
        }

        if abs(it.weight - weight) < abs(b.weight - weight) best = it_index;
    }

    return best;
}

face_chosen :: (w: *Font_Widget) {
    choice := peek(w.face_choice);
    if choice < 0 || choice >= w.faces.count || !w.has_face_fields return;

    face := w.faces[choice];
    weight := cast(s32) face.weight;
    italic := face.italic;

    edit_all(w.ed, w.target, w.weight, bytes_of(*weight));
    edit_all(w.ed, w.target, w.italic, bytes_of(*italic));
}

// A FONT field: the family drawn in its own face, which opens the font list, and a menu of the
// family's faces.
font_widget :: (ed: *Editor, target: Edit_Target, field: Field) {
    w := scoped_new(Font_Widget);
    w.ed = ed;
    w.target = target;
    w.field = field;
    w.face_choice = signal(0);
    w.weight, w.italic, w.has_face_fields = face_fields(target, field);

    on_cleanup(w, (w: *Font_Widget) {
        free_faces(w);
        array_free(w.faces);
        array_free(w.face_names);
    });

    for row(.{ gap = 6, grow = 1, align = .CENTER }) {
        node := widget(.LEAF, .CUSTOM, .{ grow = 1, width = 1, height = ROW_HEIGHT });
        node.pointer = true;
        node.paint = font_widget_paint;
        node.paint_data = w;
        node.on_click = handler(w, font_widget_open);
        set_label(node, field.label);
        w.node = node;

        if w.has_face_fields {
            refresh_faces(w);
            effect(w, refresh_faces);

            if w.face_names.count > 1 {
                menu := dropdown(w.face_names, w.face_choice, .{ width = 96, on_change = handler(w, face_chosen) });
                set_label(menu, tprint("% face", field.label));
            }
        }
    }
}
