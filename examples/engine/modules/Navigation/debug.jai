// Debug drawing: the mesh, paths and agents as colored line segments the renderer can draw.

// One line of debug geometry.
Nav_Line :: struct {
    a: Vec3;
    b: Vec3;
    color: Color;
}

// What `debug_mesh` and `debug_crowd` draw.
Nav_Debug_Flags :: enum_flags u32 {
    POLYGONS; // the outline of every polygon
    BOUNDARIES; // edges with no neighbor, the walls of the mesh
    CONNECTIONS; // the shared part of the edges between polygons
    OFF_MESH; // off-mesh links
    PATHS; // each agent's polygon path and the corners it steers by
    AGENTS; // agents' bodies, wanted and steered velocities
    OBSTACLES; // dynamic obstacles
}

// Appends lines showing the mesh, as chosen by `flags` (POLYGONS, BOUNDARIES, CONNECTIONS, OFF_MESH).
// They sit a little above the ground so that they are not hidden by it.
//
// ```jai
// lines: [..] Nav_Line;
// debug_mesh(mesh, *lines, .POLYGONS | .BOUNDARIES);
// ```
debug_mesh :: (mesh: *Nav_Mesh, lines: *[..] Nav_Line, flags: Nav_Debug_Flags) {
    lift := Vec3.{ 0, 0.03, 0 };

    for *p, index: mesh.polys {
        outline := Color.{ 0.2, 0.75, 1, 1 };
        if p.area == NAV_AREA_GRASS outline = .{ 0.3, 0.9, 0.3, 1 };
        else if p.area == NAV_AREA_WATER outline = .{ 0.2, 0.4, 1, 1 };
        else if p.area == NAV_AREA_ROAD outline = .{ 0.85, 0.75, 0.4, 1 };

        for e: 0..p.vertex_count - 1 {
            a := mesh.vertices[p.first_vertex + e] + lift;
            b := mesh.vertices[p.first_vertex + (e + 1) % p.vertex_count] + lift;

            if flags & .POLYGONS array_add(lines, .{ a, b, outline });

            if flags & .BOUNDARIES {
                joined := false;
                for k: p.first_link..p.first_link + p.link_count - 1 if mesh.links[k].kind == .EDGE && mesh.links[k].edge == e joined = true;
                if !joined array_add(lines, .{ a, b, .{ 1, 0.35, 0.2, 1 } });
            }
        }

        if flags & .CONNECTIONS {
            for k: p.first_link..p.first_link + p.link_count - 1 {
                link := mesh.links[k];
                if link.kind != .EDGE continue;
                array_add(lines, .{ link.a + lift * 1.5, link.b + lift * 1.5, .{ 1, 0.9, 0.2, 1 } });
            }
        }
    }

    if flags & .OFF_MESH {
        for link, i: mesh.off_mesh_links {
            color := ifx mesh.link_valid[i] then Color.{ 0.9, 0.3, 1, 1 } else Color.{ 1, 0.1, 0.1, 1 };
            array_add(lines, .{ link.start, link.end, color });
            debug_circle(lines, link.start, link.radius, color);
            debug_circle(lines, link.end, link.radius, color);
        }
    }
}

#scope_module

// A circle on the ground plane.
debug_circle :: (lines: *[..] Nav_Line, center: Vec3, radius: float, color: Color) {
    previous := center + Vec3.{ radius, 0, 0 };

    for i: 1..16 {
        s, c := dsincos(cast(float) i * TAU / 16);
        p := center + Vec3.{ c * radius, 0, s * radius };
        array_add(lines, .{ previous, p, color });
        previous = p;
    }
}
