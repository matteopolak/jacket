// The navigation pane: bake the navigation mesh, choose what the viewport draws of it, and edit
// the bake's and the crowd's settings. Agents, obstacles, surfaces and links are components, edited
// in the inspector like any other.

// Bakes the navigation mesh from the scene now and logs what it made.
editor_bake_navigation :: (ed: *Editor) -> Nav.Nav_Bake_Stats {
    enable_navigation(ed.game);
    update_world_matrices(*ed.game.world);
    stats := bake_navmesh(ed.game);

    log("Baked navigation: % polygons in % tiles, % links", stats.polygons, stats.tiles, stats.links);
    bump_structure(ed);

    return stats;
}

// The navigation pane's summary of the last bake.
navigation_summary :: (ed: *Editor) -> string {
    service := navigation(ed.game);
    if !service || !service.baked return "Not baked yet";

    stats := service.stats;
    return tprint("% polygons · % tiles · % links", stats.polygons, stats.tiles, stats.links);
}

navigation_stats_data :: (ed: *Editor) -> *u8 {
    service := navigation(ed.game);
    if !service return null;
    return cast(*u8) *service.stats;
}

// Builds the navigation pane.
build_navigation_pane :: (ed: *Editor) {
    service := enable_navigation(ed.game);
    t := theme();

    for scroll(.{ grow = 1 }) {
        for column(.{ gap = 8, padding = 8 }) {
            for section_card() {
                section_header("Navigation Mesh", .NAV_SURFACE, TINT_NAV);

                for section_body() {
                    for row(.{ gap = 8, align = .CENTER }) {
                        button("Bake", .{ icon = .NAV_SURFACE, tooltip = "Bake the navigation mesh from the scene's static colliders and surfaces", on_click = handler(ed, (ed: *Editor) {
                            editor_bake_navigation(ed);
                        }) });
                        label(ed, (ed: *Editor) -> string {
                            get(ed.structure_signal);
                            return navigation_summary(ed);
                        }, .{ muted = true, grow = 1 });
                    }

                    flags := Field.{ name = "debug", label = "show", kind = .FLAGS, offset = 0, size = size_of(type_of(service.debug_flags)), type = type_info(type_of(service.debug_flags)) };
                    flags.enum_info = cast(*Type_Info_Enum) flags.type;
                    field_row(ed, raw_target(*service.debug_flags, "Navigation debug"), flags);
                }
            }

            settings_section(ed, "Bake Settings", .GEAR, t.text_muted, raw_target(navigation_settings(ed.game), "Navigation bake"),
                struct_fields(cast(*Type_Info_Struct) type_info(Nav.Nav_Build_Settings),, temp));
            settings_section(ed, "Crowd", .NAV_AGENT, TINT_NAV, raw_target(crowd_settings(ed.game), "Navigation crowd"),
                struct_fields(cast(*Type_Info_Struct) type_info(Nav.Nav_Crowd_Settings),, temp));

            for section_card() {
                section_header("Last Bake", .INFO, t.text_muted);
                for section_body() stats_widget(ed, cast(*Type_Info_Struct) type_info(Nav.Nav_Bake_Stats), navigation_stats_data);
            }
        }
    }
}

// Draws the navigation debug lines in the edit view, where the game's own debug system does not
// run. Playing, the game draws them itself.
draw_navigation_overlay :: (ed: *Editor) {
    service := navigation(ed.game);
    if !service || service.debug_flags == 0 || is_playing(ed) || !service.mesh return;
    draw_navigation(ed.game, service.debug_flags);
}

// Sends the selected agents to a point on the navigation mesh. Returns how many were sent.
send_selection_to :: (ed: *Editor, point: Vec3) -> int {
    sent := 0;

    for ed.selection {
        if has(*ed.game.world, it, Nav_Agent) && set_destination(ed.game, it, point) sent += 1;
    }

    return sent;
}
