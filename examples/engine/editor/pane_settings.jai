// The settings panes: every `Render_Settings` member as a slider, check box, drop-down or colour,
// the physics world's settings and its debug-draw switches, and the editor camera's own settings.
// All of them edit plain structs through the same reflection path as the inspector, so they are
// undoable too.

// Read-only lines for a struct that changes by itself (statistics), refreshed every frame.
Stats_Data :: struct {
    ed: *Editor;
    info: *Type_Info_Struct;
    get_data: (ed: *Editor) -> *u8;
}

stats_lines :: (data: *Stats_Data) -> [..] string {
    get(data.ed.frame_signal);

    lines: [..] string;
    lines.allocator = temp;

    base := data.get_data(data.ed);
    if !base return lines;

    for field: struct_fields(data.info,, temp) {
        if field.kind == .HEADER continue;
        array_add(*lines, tprint("%: %", field.label, field_text(data.ed.game, field, base)));
    }

    return lines;
}

stats_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Stats_Data) node.paint_data;
    t := theme();
    style := Text_Style.{ font = .MONO, size = t.mono_size, color = t.text_muted };

    for stats_lines(data) draw_text(ui, node.rect.x + 2, node.rect.y + it_index * (t.mono_size + 4), it, style);
}

stats_measure :: (ui: *UI_State, node: *Node) -> Vec2 {
    data := cast(*Stats_Data) node.paint_data;
    return .{ 0, max(stats_lines(data).count, 1) * (theme().mono_size + 4) };
}

stats_widget :: (ed: *Editor, info: *Type_Info_Struct, get_data: (ed: *Editor) -> *u8) {
    data := scoped_new(Stats_Data);
    data.ed = ed;
    data.info = info;
    data.get_data = get_data;

    node := widget(.LEAF, .CUSTOM, .{});
    node.paint = stats_paint;
    node.measure = stats_measure;
    node.paint_data = data;
}

// A card styled like the inspector's component cards; put a `section_header` and a
// `section_body` in it.
section_card :: () -> Widget_Container {
    card := column(.{ gap = 0 });
    bind(card.node, card.node, card_look);
    return card;
}

// A card's title row: an icon in its tint and the title.
section_header :: (title: string, icon_kind: Icon, tint: Color) {
    for row(.{ gap = 8, align = .CENTER, padding_x = 8, min_height = 30 }) {
        icon(icon_kind, .{ size = theme().icon_size + 1, color = tint });
        label(title, .{ grow = 1 });
    }
}

// The padded column under a card's title.
section_body :: () -> Widget_Container {
    return column(.{ gap = 4, padding = 4, padding_x = 4 });
}

// One titled card of settings rows.
settings_section :: (ed: *Editor, title: string, icon_kind: Icon, tint: Color, target: Edit_Target, fields: [] Field) {
    if !fields.count return;

    for section_card() {
        section_header(title, icon_kind, tint);
        for section_body() struct_editor(ed, target, fields);
    }
}

// The fields named in `names`, in that order. A name may be "member=Label" to show it under a
// shorter label inside its section ("ssao_radius=radius" shows as Radius).
pick_fields :: (all: [] Field, names: ..string) -> [] Field {
    picked: [..] Field;
    picked.allocator = temp;

    for names {
        member, shown := it, "";
        found, left, right := split_from_left(it, #char "=");

        if found member, shown = left, right;

        field := find_field(all, member);
        if !field continue;

        copy := field.*;
        if shown.count copy.label = shown;

        array_add(*picked, copy);
    }

    return picked;
}

// Builds the render settings pane: the renderer's settings in sections, then the editor camera.
build_render_pane :: (ed: *Editor) {
    t := theme();

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            all := struct_fields(type_info(Render_Settings),, temp);
            target := raw_target(*ed.render_settings, "Render settings");

            settings_section(ed, "Image", .IMAGE, TINT_CAMERA, target, pick_fields(all,
                "exposure", "ambient", "fog_density", "fxaa=anti_aliasing", "resolution_scale"));
            settings_section(ed, "Sky", .SUN, TINT_LIGHT, target, pick_fields(all,
                "sky_top=top", "sky_horizon=horizon", "ground"));
            settings_section(ed, "Shadows", .LIGHT, TINT_LIGHT, target, pick_fields(all,
                "shadows=enabled", "shadow_size=size", "shadow_distance=distance", "cascade_split",
                "shadow_bias=bias", "shadow_normal_bias=normal_bias", "shadow_softness=softness"));
            settings_section(ed, "Ambient Occlusion", .SPHERE, t.text_muted, target, pick_fields(all,
                "ssao=enabled", "ssao_radius=radius", "ssao_intensity=intensity", "ssao_samples=samples", "ssao_strength=strength"));
            settings_section(ed, "Reflections", .MATERIAL, TINT_MESH, target, pick_fields(all,
                "ssr=enabled", "ssr_steps=steps", "ssr_thickness=thickness", "ssr_distance=distance",
                "ssr_max_roughness=max_roughness", "ssr_strength=strength"));
            settings_section(ed, "Global Illumination", .GLOBE, TINT_PHYSICS, target, pick_fields(all,
                "gi=enabled", "gi_strength=strength", "gi_spacing=probe_spacing", "gi_max_probes=max_probes",
                "gi_rays=rays", "gi_probes_per_frame=probes_per_frame", "gi_hysteresis=hysteresis"));
            settings_section(ed, "Performance", .GEAR, t.text_muted, target, pick_fields(all,
                "occlusion_culling", "reuse_frames", "cluster_far"));
            settings_section(ed, "Debug", .DEBUG, t.text_muted, target, pick_fields(all,
                "debug_view=view", "debug_lines=lines"));

            camera := struct_fields(type_info(Fly_Camera),, temp);

            settings_section(ed, "Viewport Camera", .CAMERA, TINT_CAMERA, raw_target(*ed.camera, "Camera"), pick_fields(camera,
                "fov=field_of_view", "near=near_plane", "orthographic", "ortho_size=orthographic_size",
                "speed=fly_speed", "boost=shift_boost", "sensitivity=look_sensitivity", "distance=orbit_distance"));
        }
    }
}

physics_stats_data :: (ed: *Editor) -> *u8 {
    service := physics(ed.game);
    if !service return null;
    return cast(*u8) *service.world.stats;
}

// Builds the physics pane: the world's settings, the debug-draw switches and the last step's stats.
build_physics_pane :: (ed: *Editor) {
    t := theme();

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            settings := physics_settings(ed.game);

            if !settings {
                for section_card() {
                    section_header("Physics", .RIGID_BODY, TINT_PHYSICS);

                    for section_body() {
                        label("Physics is not enabled for this game.", .{ muted = true });
                        button("Enable Physics", .{ on_click = handler(ed, (ed: *Editor) {
                            enable_physics(ed.game);
                            bump_structure(ed);
                        }) });
                    }
                }
            } else {
                service := physics(ed.game);

                settings_section(ed, "World", .RIGID_BODY, TINT_PHYSICS, raw_target(settings, "Physics settings"),
                    struct_fields(cast(*Type_Info_Struct) type_info(type_of(settings.*)),, temp));

                for section_card() {
                    section_header("Debug Draw", .EYE, t.text_muted);

                    for section_body() {
                        flags := Field.{ name = "debug", label = "show", kind = .FLAGS, offset = 0, size = 4, type = type_info(type_of(service.debug_flags)) };
                        flags.enum_info = cast(*Type_Info_Enum) flags.type;
                        field_row(ed, raw_target(*service.debug_flags, "Physics debug"), flags);
                    }
                }

                for section_card() {
                    section_header("Last Step", .INFO, t.text_muted);
                    for section_body() stats_widget(ed, cast(*Type_Info_Struct) type_info(type_of(service.world.stats)), physics_stats_data);
                }
            }
        }
    }
}
