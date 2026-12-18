// A custom inspector for Light: colour presets and a brightness readout above the usual fields. Returning true keeps the
// default field list under it; false would replace it.

inspect_light :: (light: Light, ed: *Ed.Editor, entity: Entity) -> bool {
    using UI;

    for row(.{ gap = 6 }) {
        button("Warm", .{ on_click = handler(ed, (ed: *Ed.Editor) {
            set_light_color(ed, .{ 1, 0.78, 0.55, 1 });
        }) });
        button("Neutral", .{ on_click = handler(ed, (ed: *Ed.Editor) {
            set_light_color(ed, .{ 1, 1, 1, 1 });
        }) });
        button("Cool", .{ on_click = handler(ed, (ed: *Ed.Editor) {
            set_light_color(ed, .{ 0.62, 0.78, 1, 1 });
        }) });
    }

    label(ed, (ed: *Ed.Editor) -> string {
        Ed.watch_values(ed);
        value, ok := Ed.get_component(ed, ed.primary, Light);
        return ifx ok then tprint("Brightness: % (intensity % at range %)", value.intensity * value.color.r, value.intensity, value.range) else "";
    }, .{ muted = true });

    return true;
} @Inspector

#scope_file

set_light_color :: (ed: *Ed.Editor, color: Color) {
    for Ed.selected_entities(ed) Ed.set_field(ed, it, Light, "color", color);
}
