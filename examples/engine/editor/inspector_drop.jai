// What the inspector's fields accept by drag and drop, without any widgets: the payloads of
// colours and text, the check a slot makes before it takes an entity or an asset, and which
// component type a `Component_Handle` field names. The widgets in widgets.jai call these; so do tests.

// The drag payload kinds the inspector adds to the hierarchy's "entity" and the browser's "asset/...".
COLOR_PAYLOAD :: "color";
TEXT_PAYLOAD :: "text";

// A colour in one drag payload id: four 16-bit lanes holding the channels in 1/4096ths, so a
// colour is exact to well under one 8-bit step and anything from 0 to just under 16 (HDR
// intensities) survives; channels outside that range are clamped.
//
// ```jai
// c := payload_color(color_payload(.{ 0.5, 0.25, 1, 0.75 }));
// assert(c.r == 0.5 && c.g == 0.25 && c.b == 1 && c.a == 0.75);
// ```
color_payload :: (c: Color) -> s64 {
    lane :: (v: float) -> u64 {
        return cast(u64) clamp(floor(v * 4096 + 0.5), 0, 65535);
    }

    return cast(s64) (lane(c.r) | (lane(c.g) << 16) | (lane(c.b) << 32) | (lane(c.a) << 48));
}

// The colour `color_payload` packed.
payload_color :: (id: s64) -> Color {
    bits := cast(u64) id;

    return .{
        cast(float) (bits & 0xFFFF) / 4096,
        cast(float) ((bits >> 16) & 0xFFFF) / 4096,
        cast(float) ((bits >> 32) & 0xFFFF) / 4096,
        cast(float) ((bits >> 48) & 0xFFFF) / 4096,
    };
}

// The component type a `Component_Handle(T)` type names (T's type info), or null when `type` is not one.
component_ref_target :: (type: *Type_Info) -> *Type_Info {
    if !type || type.type != .STRUCT return null;

    info := cast(*Type_Info_Struct) type;

    if info.polymorph_source_struct != type_info(Component_Handle) || !info.specified_parameters.count return null;

    parameter := info.specified_parameters[0];
    if parameter.offset_into_constant_storage < 0 return null;

    return (cast(**Type_Info) (info.constant_storage.data + parameter.offset_into_constant_storage)).*;
}

// What a slot takes: an entity (any, or one with a given component), or an asset of one type.
Slot_Rule :: struct {
    asset: bool; // else an entity
    type: *Asset_Type; // an asset slot
    component: s32 = -1; // an entity slot that wants this component; -1 takes any entity
}

// Whether a slot with this rule would take the payload: the right kind of drag, naming something
// that exists and, for a component reference, an entity that has the component.
slot_takes :: (game: *Game, rule: Slot_Rule, payload: *Drag_Payload) -> bool {
    if rule.asset {
        if payload.kind != asset_payload_kind(rule.type) return false;

        index, generation := payload_handle(payload.id);
        _, found := asset_name(game, rule.type, index, generation);

        return found;
    }

    if payload.kind != "entity" return false;

    e := payload_entity(payload.id);

    if !alive(*game.world, e) return false;
    if rule.component >= 0 return has_raw(*game.world, e, rule.component);

    return true;
}

// Drops a colour onto a COLOR field: every selected entity's field takes it, as one undo step.
// Returns whether anything changed.
drop_color :: (ed: *Editor, target: Edit_Target, field: Field, payload: *Drag_Payload) -> bool {
    if payload.kind != COLOR_PAYLOAD || field.kind != .COLOR return false;

    c := payload_color(payload.id);

    return edit_all(ed, target, field, bytes_of(*c));
}

// Drops text onto a STRING field, as one undo step. Returns whether anything changed.
drop_text :: (ed: *Editor, target: Edit_Target, field: Field, payload: *Drag_Payload) -> bool {
    if payload.kind != TEXT_PAYLOAD || field.kind != .STRING return false;

    s := intern(payload.label);

    return edit_all(ed, target, field, bytes_of(*s));
}
